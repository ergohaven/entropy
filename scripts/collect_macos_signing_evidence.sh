#!/usr/bin/env bash
# Secret-free validation and allowlisted public evidence, after signer cleanup.
set -euo pipefail
set +x
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
source "$ROOT/scripts/macos_stable_signing.sh"
[[ -z "${MACOS_CERTIFICATE_P12_BASE64:-}" && -z "${MACOS_CERTIFICATE_PASSWORD:-}" ]] || {
    echo 'Evidence collection must not receive signing credentials' >&2; exit 1;
}
: "${RUNNER_TEMP:?Missing runner temp directory}"
SOURCE_SHA="${GITHUB_SHA:-}"
if [[ -n "${ENTROPY_LOCAL_SIGNING_SHA:-}" ]]; then
    [[ "${GITHUB_ACTIONS:-}" != true && -z "${GITHUB_RUN_ID:-}" && "$(uname -s)" == Darwin ]] || exit 1
    TRACKED_STATUS="$(git -C "$ROOT" status --porcelain --untracked-files=no)"
    [[ -z "$TRACKED_STATUS" ]] || exit 1
    SOURCE_SHA="$ENTROPY_LOCAL_SIGNING_SHA"
fi
[[ "$SOURCE_SHA" =~ ^[0-9a-f]{40}$ ]] || exit 1
[[ "$(git -C "$ROOT" rev-parse HEAD)" == "$SOURCE_SHA" ]] || exit 1
case "${TARGET:-}" in
    universal) [[ -n "${ENTROPY_LOCAL_SIGNING_SHA:-}" ]] || exit 1; ARCH=universal ;;
    aarch64-apple-darwin) ARCH=arm64 ;;
    x86_64-apple-darwin) ARCH=x86_64 ;;
    *) exit 1 ;;
esac
EXPECTED_CLEANUP=$'temporary_keychain_deleted=yes\nsearch_list_restored=yes'
QUALIFIED_ARM=''
DMG_DIR="$ROOT/dist/macos"
if [[ -n "${ENTROPY_LOCAL_SIGNING_SHA:-}" ]]; then
    [[ "$ARCH" == universal ]] || exit 1
    QUALIFIED_ARM="${ENTROPY_LOCAL_ARM64_SHA256:?Missing qualified arm64 executable SHA-256}"
    QUALIFIED_INTEL="${ENTROPY_LOCAL_X86_64_SHA256:?Missing qualified x86_64 executable SHA-256}"
    [[ "$QUALIFIED_ARM" =~ ^[0-9a-f]{64}$ && "$QUALIFIED_INTEL" =~ ^[0-9a-f]{64}$ ]] || exit 1
    EXPECTED_CLEANUP+=$'\n'"qualified_arm64_sha256=$QUALIFIED_ARM"$'\n'"qualified_x86_64_sha256=$QUALIFIED_INTEL"
    DMG_DIR="$ROOT/dist/macos-universal"
    DMGS=("$DMG_DIR"/*.dmg)
    [[ "${#DMGS[@]}" == 1 && -f "${DMGS[0]}" && ! -L "${DMGS[0]}" ]] || exit 1
    DMG_SHA="$(shasum -a 256 < "${DMGS[0]}")"
    EXPECTED_CLEANUP+=$'\n'"signed_dmg_sha256=${DMG_SHA%% *}"
fi
[[ "$(< "$RUNNER_TEMP/entropy-signing-cleanup.txt")" == "$EXPECTED_CLEANUP" ]] || {
    echo 'Missing successful signing cleanup evidence' >&2; exit 1;
}
DMGS=("$DMG_DIR"/*.dmg)
[[ "${#DMGS[@]}" == 1 && -f "${DMGS[0]}" ]] || exit 1
hdiutil verify "${DMGS[0]}" >/dev/null
WORK="$(mktemp -d "$RUNNER_TEMP/entropy-public-check.XXXXXX")"
MOUNT="$WORK/mount"
mkdir "$MOUNT"
MOUNTED=0
cleanup() {
    local status=$?
    trap - EXIT
    if [[ "$MOUNTED" == 1 ]]; then
        if ! hdiutil detach "$MOUNT" >/dev/null 2>&1; then
            echo 'Failed to detach validation DMG' >&2
            exit 1
        fi
    fi
    rm -rf "$WORK" || exit 1
    exit "$status"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
# Set before attach: even a partially successful attach must be cleaned up.
MOUNTED=1
hdiutil attach -readonly -nobrowse -mountpoint "$MOUNT" "${DMGS[0]}" >/dev/null
[[ -d "$MOUNT/Entropy.app" && -L "$MOUNT/Applications" &&
   "$(readlink "$MOUNT/Applications")" == /Applications ]] || exit 1
shopt -s nullglob
VISIBLE=("$MOUNT"/*)
[[ "${#VISIBLE[@]}" == 2 ]] || exit 1
if [[ "$ARCH" == universal ]]; then
    archs="$(lipo -archs "$MOUNT/Entropy.app/Contents/MacOS/entropy")"
    [[ "$archs" == 'arm64 x86_64' || "$archs" == 'x86_64 arm64' ]] || exit 1
else
    lipo "$MOUNT/Entropy.app/Contents/MacOS/entropy" -verify_arch "$ARCH"
fi
for component in "$MOUNT/Entropy.app/Contents/MacOS/entropy" "$MOUNT/Entropy.app"; do
    if [[ "$ARCH" == universal ]]; then
        for cpu in arm64 x86_64; do
            macos_verify_stable_signature "$component" "$MACOS_RELEASE_CERTIFICATE_SHA1" com.ergohaven.entropy "$cpu"
        done
    else
        macos_verify_stable_signature "$component" "$MACOS_RELEASE_CERTIFICATE_SHA1" com.ergohaven.entropy
    fi
done
hdiutil detach "$MOUNT" >/dev/null
MOUNTED=0
# Never upload keychains, importer output, raw security diagnostics, ZIPs or logs.
OUT="$ROOT/dist/signing-test"
if [[ "$ARCH" == universal ]]; then
    OUT="$ROOT/dist/release-signing-evidence-universal"
    mkdir "$OUT"  # Never replace an existing release proof.
    [[ "$(shasum -a 256 < "${DMGS[0]}")" == "$DMG_SHA" ]] || exit 1
else
    rm -rf "$OUT"
    mkdir -p "$OUT"
    cp "${DMGS[0]}" "$OUT/entropy-signing-test-$ARCH.dmg"
fi
{
    printf 'source_sha=%s\ntarget=%s\ncertificate_sha1=%s\n' \
        "$SOURCE_SHA" "$TARGET" "$MACOS_RELEASE_CERTIFICATE_SHA1"
    printf 'bundle_id=com.ergohaven.entropy\ndesignated_requirement=%s\n' \
        "$(macos_stable_designated_requirement "$MACOS_RELEASE_CERTIFICATE_SHA1" com.ergohaven.entropy)"
    printf '%s\n' 'binary_and_bundle_signature=verified' 'dmg_integrity=verified' \
        'readonly_mounted_dmg=verified' 'applications_symlink=verified' \
        'temporary_keychain_deleted=yes' 'search_list_restored=yes'
    if [[ "$ARCH" == universal ]]; then
        printf 'qualified_arm64_sha256=%s\nqualified_x86_64_sha256=%s\n' "$QUALIFIED_ARM" "$QUALIFIED_INTEL"
    fi
} > "$OUT/signing-evidence.txt"
if [[ "$ARCH" == universal ]]; then
    (cd "$OUT" && { printf '%s  entropy-signing-test-universal.dmg\n' "${DMG_SHA%% *}"; shasum -a 256 signing-evidence.txt; } > SHA256SUMS)
else
    (cd "$OUT" && shasum -a 256 "entropy-signing-test-$ARCH.dmg" signing-evidence.txt > SHA256SUMS)
fi
