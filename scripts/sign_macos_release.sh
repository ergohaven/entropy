#!/usr/bin/env bash
# Release packaging only: Cargo and the importer are built before this step.
set -euo pipefail
set +x
# Keep credentials out of all child environments except the importer.
CERTIFICATE_P12_BASE64="${MACOS_CERTIFICATE_P12_BASE64:-}"
CERTIFICATE_PASSWORD="${MACOS_CERTIFICATE_PASSWORD:-}"
export -n CERTIFICATE_P12_BASE64 CERTIFICATE_PASSWORD
unset MACOS_CERTIFICATE_P12_BASE64 MACOS_CERTIFICATE_PASSWORD
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
source "$ROOT/scripts/macos_stable_signing.sh"
if [[ -n "${ENTROPY_LOCAL_SIGNING_SHA:-}" ]]; then
    [[ "${GITHUB_ACTIONS:-}" != true && -z "${GITHUB_RUN_ID:-}" &&
       "$ENTROPY_LOCAL_SIGNING_SHA" =~ ^[0-9a-f]{40}$ && "$(uname -s)" == Darwin ]] || {
        echo 'Local release signing requires a native macOS build host outside Actions' >&2; exit 1;
    }
    HEAD_SHA="$(git -C "$ROOT" rev-parse HEAD)"
    TRACKED_STATUS="$(git -C "$ROOT" status --porcelain --untracked-files=no)"
    [[ "$HEAD_SHA" == "$ENTROPY_LOCAL_SIGNING_SHA" && -z "$TRACKED_STATUS" ]] || {
        echo 'Local release signing requires the exact clean source commit' >&2; exit 1;
    }
    case "${TARGET:-}:$(uname -m)" in
        universal:arm64|universal:x86_64) ;;
        *) echo 'Local release signing requires the native target architecture' >&2; exit 1 ;;
    esac
    [[ "$(sysctl -in sysctl.proc_translated 2>/dev/null || true)" != 1 ]] || exit 1
elif ! [[ "${GITHUB_REPOSITORY:-}" == ergohaven/entropy && (
   ( "${GITHUB_EVENT_NAME:-}" == push && "${GITHUB_REF:-}" == refs/tags/v0.* ) ||
   ( "${GITHUB_EVENT_NAME:-}" == workflow_dispatch &&
     "${GITHUB_REF:-}" == refs/heads/ci/macos-signing-validation-pr195 &&
     "${MACOS_SIGNING_TEST:-}" == 1 ) ||
   ( "${GITHUB_EVENT_NAME:-}" == workflow_dispatch &&
     "${GITHUB_REF:-}" == refs/heads/main &&
     "${GITHUB_WORKFLOW_REF:-}" == ergohaven/entropy/.github/workflows/release.yml@refs/heads/main &&
     "${ENTROPY_RELEASE_CANDIDATE:-}" == 1 )
) ]]; then
    echo 'Signing is restricted to upstream release tags, opted-in release preparation or a native local release checkout' >&2
    exit 1
fi
[[ -n "$CERTIFICATE_P12_BASE64" && -n "$CERTIFICATE_PASSWORD" ]] || {
    echo 'Missing signing credentials; refusing ad-hoc release' >&2; exit 1;
}

[[ "$(uname -s)" == Darwin ]] || { echo 'Requires macOS' >&2; exit 1; }
: "${RUNNER_TEMP:?Missing runner temp directory}"
: "${TARGET:?Missing macOS target}"
case "$TARGET" in
    universal) [[ -n "${ENTROPY_LOCAL_SIGNING_SHA:-}" ]] || exit 1 ;;
    aarch64-apple-darwin|x86_64-apple-darwin) ;;
    *) exit 1 ;;
esac
[[ -x "$RUNNER_TEMP/entropy-certificate-import" ]] || {
    echo 'Compile the certificate importer before providing credentials' >&2; exit 1;
}
umask 077
# Only fixed public success markers may leave the signing process. Remove stale
# evidence before doing anything with a keychain; failures never retain a pass.
rm -f "$RUNNER_TEMP/entropy-signing-cleanup.txt"
QUALIFIED_ARM=''
QUALIFIED_INTEL=''
SIGNED_DMG_SHA=''
TARGET_ROOT="${CARGO_TARGET_DIR:-$ROOT/target}"
if [[ -n "${ENTROPY_LOCAL_SIGNING_SHA:-}" ]]; then
    QUALIFIED_ARM="${ENTROPY_LOCAL_ARM64_SHA256:?Missing qualified arm64 executable SHA-256}"
    QUALIFIED_INTEL="${ENTROPY_LOCAL_X86_64_SHA256:?Missing qualified x86_64 executable SHA-256}"
    [[ "$TARGET_ROOT" == /* ]] || { echo 'Use an absolute CARGO_TARGET_DIR for local signing' >&2; exit 1; }
    [[ ! -e "$ROOT/dist/macos-universal" && ! -L "$ROOT/dist/macos-universal" ]] || {
        echo 'Universal output already exists; preserve it before a new signing run' >&2; exit 1;
    }
fi
# Snapshot stays in memory; preserve quoted paths, including spaces.
ORIGINAL_KEYCHAINS="$(security list-keychains -d user)"
SIGNING_DIR="$(mktemp -d "$RUNNER_TEMP/entropy-signing.XXXXXX")"
KEYCHAIN="$SIGNING_DIR/signing.keychain-db"
set_search_list() {
    local keychain
    local paths=()
    while read -r keychain; do
        keychain="${keychain#\"}"
        keychain="${keychain%\"}"
        [[ -z "$keychain" ]] || paths+=("$keychain")
    done <<< "$ORIGINAL_KEYCHAINS"
    if [[ "${1:-}" == register ]]; then paths+=("$KEYCHAIN"); fi
    security list-keychains -d user -s "${paths[@]}"
}
cleanup() {
    local status=$? failed=0 restored=''
    trap - EXIT
    # Delete first: security may itself update the list on deletion.
    if [[ -e "$KEYCHAIN" ]]; then
        security delete-keychain "$KEYCHAIN" >/dev/null 2>&1 || failed=1
    fi
    set_search_list >/dev/null 2>&1 || failed=1
    restored="$(security list-keychains -d user 2>/dev/null)" || failed=1
    [[ "$restored" == "$ORIGINAL_KEYCHAINS" ]] || failed=1
    rm -rf "$SIGNING_DIR" || failed=1
    [[ ! -e "$SIGNING_DIR" && ! -e "$KEYCHAIN" ]] || failed=1
    if [[ "$failed" != 0 ]]; then
        echo 'Failed to clean up signing keychain or restore search list' >&2
        exit 1
    fi
    if [[ "$status" == 0 ]]; then
        printf '%s\n' 'temporary_keychain_deleted=yes' 'search_list_restored=yes' \
            > "$RUNNER_TEMP/entropy-signing-cleanup.txt"
        if [[ -n "$QUALIFIED_ARM" ]]; then
            printf 'qualified_arm64_sha256=%s\nqualified_x86_64_sha256=%s\nsigned_dmg_sha256=%s\n' \
                "$QUALIFIED_ARM" "$QUALIFIED_INTEL" "$SIGNED_DMG_SHA" \
                >> "$RUNNER_TEMP/entropy-signing-cleanup.txt"
        fi
    fi
    exit "$status"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
if [[ "$TARGET" == universal ]]; then
    staged="$SIGNING_DIR/target/universal/release"
    mkdir -p "$staged"
    cp "$TARGET_ROOT/aarch64-apple-darwin/release/entropy" "$SIGNING_DIR/arm64"
    cp "$TARGET_ROOT/x86_64-apple-darwin/release/entropy" "$SIGNING_DIR/x86_64"
    bash "$ROOT/scripts/verify_sha256.sh" "$SIGNING_DIR/arm64" "$QUALIFIED_ARM"
    bash "$ROOT/scripts/verify_sha256.sh" "$SIGNING_DIR/x86_64" "$QUALIFIED_INTEL"
    [[ "$(lipo -archs "$SIGNING_DIR/arm64")" == arm64 &&
       "$(lipo -archs "$SIGNING_DIR/x86_64")" == x86_64 ]] || exit 1
    lipo -create "$SIGNING_DIR/arm64" "$SIGNING_DIR/x86_64" -output "$staged/entropy"
    for cpu in arm64 x86_64; do
        lipo "$staged/entropy" -thin "$cpu" -output "$SIGNING_DIR/$cpu.roundtrip"
        cmp "$SIGNING_DIR/$cpu" "$SIGNING_DIR/$cpu.roundtrip"
    done
    chmod 755 "$staged/entropy"
    TARGET_ROOT="$SIGNING_DIR/target"
fi
KEYCHAIN_PASSWORD="$(openssl rand -hex 32)"
security create-keychain -p "$KEYCHAIN_PASSWORD" "$KEYCHAIN" >/dev/null 2>&1
security set-keychain-settings -lut 21600 "$KEYCHAIN" >/dev/null 2>&1
security unlock-keychain -p "$KEYCHAIN_PASSWORD" "$KEYCHAIN" >/dev/null 2>&1
# Only this importer receives P12/password; raw diagnostics are never logged.
MACOS_CERTIFICATE_P12_BASE64="$CERTIFICATE_P12_BASE64" \
    MACOS_CERTIFICATE_PASSWORD="$CERTIFICATE_PASSWORD" \
    "$RUNNER_TEMP/entropy-certificate-import" "$KEYCHAIN" >/dev/null 2>&1
unset CERTIFICATE_P12_BASE64 CERTIFICATE_PASSWORD
security set-key-partition-list -S apple-tool:,apple:,codesign: -s \
    -k "$KEYCHAIN_PASSWORD" "$KEYCHAIN" >/dev/null 2>&1
unset KEYCHAIN_PASSWORD
# find-identity -v excludes untrusted self-signed certificates; pin the public cert.
security find-certificate -a -Z "$KEYCHAIN" |
    grep -Fx "SHA-1 hash: $MACOS_RELEASE_CERTIFICATE_SHA1" >/dev/null
set_search_list register >/dev/null 2>&1
CARGO_TARGET_DIR="$TARGET_ROOT" CODESIGN_IDENTITY="$MACOS_RELEASE_CERTIFICATE_SHA1" CODESIGN_KEYCHAIN="$KEYCHAIN" \
    BUNDLE_ID=com.ergohaven.entropy REQUIRE_STABLE_SIGNING=1 SKIP_BUILD=1 \
    bash "$ROOT/scripts/build_macos_app.sh"
if [[ "$TARGET" == universal ]]; then
    dmgs=("$ROOT"/dist/macos-universal/*.dmg)
    [[ "${#dmgs[@]}" == 1 && -f "${dmgs[0]}" && ! -L "${dmgs[0]}" ]] || exit 1
    SIGNED_DMG_SHA="$(shasum -a 256 < "${dmgs[0]}")"
    SIGNED_DMG_SHA="${SIGNED_DMG_SHA%% *}"
fi
