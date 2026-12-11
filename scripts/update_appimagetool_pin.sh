#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PIN_FILE="${APPIMAGETOOL_PIN_FILE:-$ROOT/scripts/appimagetool_pin.sh}"
RELEASE="${1:-}"
# Every architecture moves together: a pin file where x86_64 and aarch64 point
# at different releases would build different tools under one version.
ARCHES=(x86_64 aarch64)

if [[ -z "$RELEASE" ]]; then
  echo "Usage: bash $0 <immutable-release-tag>" >&2
  exit 2
fi

if [[ "$RELEASE" == "continuous" || ! "$RELEASE" =~ ^[A-Za-z0-9][A-Za-z0-9._-]*$ ]]; then
  echo "Release tag must be immutable and contain only letters, digits, dots, underscores, or hyphens" >&2
  exit 2
fi

if [[ ! -f "$PIN_FILE" ]]; then
  echo "Cannot update missing pin file: $PIN_FILE" >&2
  exit 1
fi

DOWNLOAD="$(mktemp)"
PIN_TMP="$(mktemp "${PIN_FILE}.tmp.XXXXXX")"
trap 'rm -f "$DOWNLOAD" "$PIN_TMP"' EXIT

hash_file() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | awk '{print $1}'
  else
    echo "No SHA-256 utility found (expected sha256sum or shasum)" >&2
    return 1
  fi
}

# All downloads finish before the pin file is touched: a failure part-way
# leaves the previous pins intact.
SHA256_X86_64=""
SHA256_AARCH64=""
for arch in "${ARCHES[@]}"; do
  URL="https://github.com/AppImage/AppImageKit/releases/download/$RELEASE/appimagetool-$arch.AppImage"
  curl --fail --location --retry 3 --silent --show-error "$URL" --output "$DOWNLOAD"
  sha256="$(hash_file "$DOWNLOAD")"
  case "$arch" in
    x86_64) SHA256_X86_64="$sha256" ;;
    aarch64) SHA256_AARCH64="$sha256" ;;
  esac
done

if ! awk \
  -v release="$RELEASE" \
  -v sha256_x86_64="$SHA256_X86_64" \
  -v sha256_aarch64="$SHA256_AARCH64" \
  '
    /^readonly APPIMAGETOOL_PINNED_RELEASE=/ {
      print "readonly APPIMAGETOOL_PINNED_RELEASE=\"" release "\""
      found_release = 1
      next
    }
    /^readonly APPIMAGETOOL_PINNED_SHA256_X86_64=/ {
      print "readonly APPIMAGETOOL_PINNED_SHA256_X86_64=\"" sha256_x86_64 "\""
      found_x86_64 = 1
      next
    }
    /^readonly APPIMAGETOOL_PINNED_SHA256_AARCH64=/ {
      print "readonly APPIMAGETOOL_PINNED_SHA256_AARCH64=\"" sha256_aarch64 "\""
      found_aarch64 = 1
      next
    }
    { print }
    END { exit !(found_release && found_x86_64 && found_aarch64) }
  ' "$PIN_FILE" > "$PIN_TMP"; then
  echo "Pin file does not contain all expected AppImageTool constants: $PIN_FILE" >&2
  exit 1
fi

mv "$PIN_TMP" "$PIN_FILE"
chmod 0644 "$PIN_FILE"
trap - EXIT
rm -f "$DOWNLOAD"

echo "Pinned AppImageTool release $RELEASE (x86_64 $SHA256_X86_64, aarch64 $SHA256_AARCH64)"
