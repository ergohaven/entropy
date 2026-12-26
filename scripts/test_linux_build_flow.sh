#!/usr/bin/env bash
# Real Taskfile/packager with controlled Cargo, nfpm and appimagetool inputs.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TASK="$(command -v "${TASK_BIN:-task}")"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/entropy-build-flow.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
PROJECT="$WORK/project"
mkdir -p "$PROJECT/scripts" "$PROJECT/assets/icons" "$WORK/bin"
cp "$ROOT/Taskfile.yml" "$ROOT/Cargo.toml" "$PROJECT/"
cp "$ROOT/scripts/"{build_linux_appimage,appimagetool_pin,public_version,pkg_version,verify_sha256,glibc_baseline}.sh "$PROJECT/scripts/"
cp -r "$ROOT/packaging" "$PROJECT/"
cp -r "$ROOT/assets/icons/hicolor" "$PROJECT/assets/icons/"

cat > "$WORK/bin/cargo" <<'EOF'
#!/usr/bin/env bash
set -eu
printf '%s\n' "$*" >> "$CARGO_CALLS"
mkdir -p "${CARGO_TARGET_DIR:-target}/release"
cp "$ELF_FIXTURE" "${CARGO_TARGET_DIR:-target}/release/entropy"
EOF
cat > "$WORK/bin/nfpm" <<'EOF'
#!/usr/bin/env bash
set -eu
cmp "$ELF_FIXTURE" target/nfpm/entropy
printf '%s\n' "$*" >> "$NFPM_CALLS"
EOF
cat > "$WORK/appimagetool" <<'EOF'
#!/usr/bin/env bash
set -eu
if [[ "$1" == --appimage-extract ]]; then
  mkdir -p squashfs-root/usr/lib/appimagekit
  cp "$0" squashfs-root/AppRun
  cp "$0" squashfs-root/usr/lib/appimagekit/mksquashfs
  exit
fi
[[ "$*" == *' -processors 1' ]] && exit 0
cmp "$ELF_FIXTURE" "$3/usr/bin/entropy-eh"
[[ "${FAIL_PACKAGING:-0}" != 1 ]] || exit 7
cp "$3/usr/bin/entropy-eh" "$4"
EOF
chmod +x "$WORK/bin/"{cargo,nfpm} "$WORK/appimagetool"

export PATH="$WORK/bin:$PATH" CARGO_CALLS="$WORK/cargo.calls" NFPM_CALLS="$WORK/nfpm.calls"
export ELF_FIXTURE=/bin/true APPIMAGETOOL="$WORK/appimagetool"
export CARGO_TARGET_DIR="$WORK/shared target" SOURCE_DATE_EPOCH=315532800
APPIMAGETOOL_SHA256="$(sha256sum < "$APPIMAGETOOL")"
export APPIMAGETOOL_SHA256="${APPIMAGETOOL_SHA256%% *}"
cd "$PROJECT"
# One actual Task execution, not a grep of the YAML.
: > "$CARGO_CALLS"
"$TASK" linux:appimage
[[ "$(wc -l < "$CARGO_CALLS")" == 1 ]] || { echo 'linux:appimage must build exactly once' >&2; exit 1; }
[[ "$(<"$CARGO_CALLS")" == 'build --release --locked --bin entropy' ]]
[[ ! -e "$NFPM_CALLS" ]]

: > "$CARGO_CALLS"
"$TASK" linux:all
[[ "$(wc -l < "$CARGO_CALLS")" == 1 ]] || { echo 'linux:all must build exactly once' >&2; exit 1; }
[[ "$(wc -l < "$NFPM_CALLS")" == 3 ]]

: > "$CARGO_CALLS"
mkdir -p dist/retry
OUT=dist/retry/entropy.AppImage
BIN="$CARGO_TARGET_DIR/release/entropy"
SHA="$(sha256sum < "$BIN")"
SHA="${SHA%% *}"
if FAIL_PACKAGING=1 scripts/build_linux_appimage.sh v0.8 "$OUT" --from-binary "$BIN" "$SHA"; then
  echo 'Expected packing failure' >&2
  exit 1
fi
[[ ! -e "$OUT" && ! -s "$CARGO_CALLS" ]]
if scripts/build_linux_appimage.sh v0.8 "$OUT" --from-binary "$BIN" "$(printf '%064d' 0)" > "$WORK/rejected" 2>&1; then
  echo 'Expected wrong executable digest to be rejected' >&2
  exit 1
fi
grep -q 'SHA-256 mismatch' "$WORK/rejected"
[[ ! -e "$OUT" && ! -s "$CARGO_CALLS" ]]
scripts/build_linux_appimage.sh v0.8 "$OUT" --from-binary "$BIN" "$SHA"
[[ ! -s "$CARGO_CALLS" ]]
cmp "$BIN" "$OUT"
echo 'AppImage and full Linux build share one compile; packaging retry uses none'
