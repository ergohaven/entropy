#!/usr/bin/env bash

# These constants are consumed by scripts that source this file. Update them
# with `bash scripts/update_appimagetool_pin.sh <immutable-release-tag>`.
# Written as POSIX sh: the toolchain image sources it with `.` from /bin/sh.
# shellcheck disable=SC2034
readonly APPIMAGETOOL_PINNED_RELEASE="12"
readonly APPIMAGETOOL_PINNED_SHA256_X86_64="d918b4df547b388ef253f3c9e7f6529ca81a885395c31f619d9aaf7030499a13"
readonly APPIMAGETOOL_PINNED_SHA256_AARCH64="c9d058310a4e04b9fbbd81340fff2b5fb44943a630b31881e321719f271bd41a"

# appimagetool_arch [machine] — AppImage architecture name for a `uname -m`
# value (the host by default). appimagetool runs natively and embeds a runtime
# for its own architecture, so the tool is always the host's build.
appimagetool_arch() {
	case "${1:-$(uname -m)}" in
	x86_64 | amd64) echo x86_64 ;;
	aarch64 | arm64) echo aarch64 ;;
	*)
		echo "no pinned appimagetool for '${1:-$(uname -m)}' (supported: x86_64, aarch64)" >&2
		return 1
		;;
	esac
}

# appimagetool_pinned_url <x86_64|aarch64>
appimagetool_pinned_url() {
	appimagetool_pinned_sha256 "$1" >/dev/null || return 1
	echo "https://github.com/AppImage/AppImageKit/releases/download/$APPIMAGETOOL_PINNED_RELEASE/appimagetool-$1.AppImage"
}

# appimagetool_pinned_sha256 <x86_64|aarch64> — an unknown architecture fails
# instead of meaning "download without verification".
appimagetool_pinned_sha256() {
	case "$1" in
	x86_64) echo "$APPIMAGETOOL_PINNED_SHA256_X86_64" ;;
	aarch64) echo "$APPIMAGETOOL_PINNED_SHA256_AARCH64" ;;
	*)
		echo "no pinned appimagetool SHA-256 for '$1'" >&2
		return 1
		;;
	esac
}
