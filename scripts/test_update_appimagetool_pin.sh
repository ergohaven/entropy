#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
UPDATE="$ROOT/scripts/update_appimagetool_pin.sh"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

hash_file() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  else
    shasum -a 256 "$1" | awk '{print $1}'
  fi
}

PIN_FILE="$TMP_DIR/appimagetool_pin.sh"
cat > "$PIN_FILE" <<'EOF'
readonly APPIMAGETOOL_PINNED_RELEASE="11"
readonly APPIMAGETOOL_PINNED_SHA256_X86_64="0000000000000000000000000000000000000000000000000000000000000000"
readonly APPIMAGETOOL_PINNED_SHA256_AARCH64="1111111111111111111111111111111111111111111111111111111111111111"
appimagetool_arch() { :; }
EOF
cp "$PIN_FILE" "$TMP_DIR/original_pin.sh"

# Distinct payloads per architecture: a swapped or shared hash must not pass.
FIXTURES="$TMP_DIR/fixtures"
mkdir -p "$FIXTURES"
printf 'trusted AppImageTool x86_64 release\n' > "$FIXTURES/appimagetool-x86_64.AppImage"
printf 'trusted AppImageTool aarch64 release\n' > "$FIXTURES/appimagetool-aarch64.AppImage"
EXPECTED_X86_64="$(hash_file "$FIXTURES/appimagetool-x86_64.AppImage")"
EXPECTED_AARCH64="$(hash_file "$FIXTURES/appimagetool-aarch64.AppImage")"

STUB_BIN="$TMP_DIR/bin"
mkdir -p "$STUB_BIN"
cat > "$STUB_BIN/curl" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail

output=""
url=""
for ((index = 1; index <= $#; index += 1)); do
  case "${!index}" in
    --output)
      next_index=$((index + 1))
      output="${!next_index}"
      ;;
    https://*) url="${!index}" ;;
  esac
done

[[ -n "$output" && -n "$url" ]]
printf '%s\n' "$*" >> "$APPIMAGETOOL_UPDATE_CURL_ARGS"
cp "$APPIMAGETOOL_UPDATE_FIXTURES/${url##*/}" "$output"
EOF
chmod 0755 "$STUB_BIN/curl"

run_update() {
  PATH="$STUB_BIN:$PATH" \
    APPIMAGETOOL_PIN_FILE="$PIN_FILE" \
    APPIMAGETOOL_UPDATE_FIXTURES="$FIXTURES" \
    APPIMAGETOOL_UPDATE_CURL_ARGS="$TMP_DIR/curl-args" \
    bash "$UPDATE" "$@"
}

run_update 12

# shellcheck disable=SC1090
source "$PIN_FILE"
[[ "$APPIMAGETOOL_PINNED_RELEASE" == "12" ]]
[[ "$APPIMAGETOOL_PINNED_SHA256_X86_64" == "$EXPECTED_X86_64" ]]
[[ "$APPIMAGETOOL_PINNED_SHA256_AARCH64" == "$EXPECTED_AARCH64" ]]
[[ "$(<"$TMP_DIR/curl-args")" == *"/releases/download/12/appimagetool-x86_64.AppImage"* ]]
[[ "$(<"$TMP_DIR/curl-args")" == *"/releases/download/12/appimagetool-aarch64.AppImage"* ]]
# Everything that is not a pinned constant survives the rewrite.
grep -qxF 'appimagetool_arch() { :; }' "$PIN_FILE"

cp "$PIN_FILE" "$TMP_DIR/updated_pin.sh"

# A release missing one architecture fails before the pin file moves.
rm "$FIXTURES/appimagetool-aarch64.AppImage"
if run_update 13 2>/dev/null; then
  echo "Expected a release without an aarch64 tool to be rejected" >&2
  exit 1
fi
cmp -s "$PIN_FILE" "$TMP_DIR/updated_pin.sh"

if run_update continuous; then
  echo "Expected the mutable continuous tag to be rejected" >&2
  exit 1
fi
cmp -s "$PIN_FILE" "$TMP_DIR/updated_pin.sh"

if run_update '12/../continuous'; then
  echo "Expected an unsafe release tag to be rejected" >&2
  exit 1
fi

cmp -s "$PIN_FILE" "$TMP_DIR/updated_pin.sh"

echo "AppImageTool pin update tests passed"
