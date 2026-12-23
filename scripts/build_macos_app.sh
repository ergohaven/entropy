#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if (( $# != 0 )) && { (( $# != 3 )) || [[ "$1" != --from-binary || -z "$2" ]]; }; then
    echo "Usage: $0 [--from-binary path sha256]" >&2
    exit 2
fi
FROM_BINARY="${2:-}"
APP_NAME="${APP_NAME:-Entropy}"
BUNDLE_ID="${BUNDLE_ID:-com.ergohaven.entropy}"
CODESIGN_IDENTITY="${CODESIGN_IDENTITY:--}"
source "$ROOT/scripts/macos_stable_signing.sh"
REQUIRE_STABLE_SIGNING="${REQUIRE_STABLE_SIGNING:-0}"
macos_validate_stable_signing_configuration "$CODESIGN_IDENTITY" \
    "$REQUIRE_STABLE_SIGNING" "$MACOS_RELEASE_CERTIFICATE_SHA1" "$BUNDLE_ID"
if [[ "$CODESIGN_IDENTITY" != "-" ]]; then
    [[ "$CODESIGN_IDENTITY" == "$MACOS_RELEASE_CERTIFICATE_SHA1" &&
       "$BUNDLE_ID" == com.ergohaven.entropy ]] || {
        echo 'Stable signing requires the pinned certificate and bundle ID' >&2; exit 1;
    }
fi
[[ "${SKIP_BUILD:-0}" == 0 || "${SKIP_BUILD:-0}" == 1 ]] || exit 1
if [[ "$REQUIRE_STABLE_SIGNING" == 1 && "${SKIP_BUILD:-0}" != 1 ]]; then
    echo 'Build before importing release credentials; set SKIP_BUILD=1 for packaging' >&2
    exit 1
fi
if [[ -n "$FROM_BINARY" && ( "$REQUIRE_STABLE_SIGNING" == 1 || "$CODESIGN_IDENTITY" != '-' ) ]]; then
    echo 'Stable signing requires the qualified release input, not --from-binary' >&2
    exit 1
fi
MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-10.15}"
export MACOSX_DEPLOYMENT_TARGET

VERSION="$(sh "$ROOT/scripts/public_version.sh")"

target_arch_label() {
	case "$1" in
	aarch64-apple-darwin) echo "arm64" ;;
	x86_64-apple-darwin) echo "x86_64" ;;
	*) echo "${1%%-*}" ;;
	esac
}

current_arch_label() {
	case "$(uname -m)" in
	aarch64) echo "arm64" ;;
	*) uname -m ;;
	esac
}

running_under_rosetta() {
	[[ "$(sysctl -in sysctl.proc_translated 2>/dev/null || true)" == "1" ]]
}

target_root() {
	echo "${CARGO_TARGET_DIR:-$ROOT/target}"
}

validate_binary_arch() {
	local binary="$1"
	if ! command -v lipo >/dev/null 2>&1; then
		[[ -z "$FROM_BINARY" ]] || { echo 'lipo is required for --from-binary' >&2; exit 1; }
		echo "lipo not found; skipped binary architecture validation"
		return
	fi

	local archs
	archs="$(lipo -archs "$binary")"
	if [[ "$ARCH" == universal ]]; then
		[[ "$archs" == 'x86_64 arm64' || "$archs" == 'arm64 x86_64' ]] || {
			echo "Expected exactly two universal slices, found: $archs" >&2; exit 1;
		}
		return
	fi
	if [[ " $archs " != *" $ARCH "* || ( -n "$FROM_BINARY" && "$archs" != "$ARCH" ) ]]; then
		echo "Expected $binary to match architecture '$ARCH', found: $archs" >&2
		exit 1
	fi
}

TARGET="${TARGET:-}"
if [[ "$TARGET" == universal ]]; then
	[[ "$REQUIRE_STABLE_SIGNING" == 1 && -n "${ENTROPY_LOCAL_SIGNING_SHA:-}" ]] || exit 1
	command -v lipo >/dev/null && command -v hdiutil >/dev/null || exit 1
	BIN="$(target_root)/universal/release/entropy"
	ARCH=universal
elif [[ -n "$TARGET" ]]; then
	BUILD_ARGS=(--release --locked --bin entropy --target "$TARGET")
	BIN="$(target_root)/$TARGET/release/entropy"
	ARCH="$(target_arch_label "$TARGET")"
else
	if running_under_rosetta; then
		echo "Refusing implicit macOS build while the shell is running under Rosetta." >&2
		echo "Run from a native arm64 shell or set TARGET=aarch64-apple-darwin explicitly." >&2
		exit 1
	fi
	BUILD_ARGS=(--release --locked --bin entropy)
	BIN="$(target_root)/release/entropy"
	ARCH="$(current_arch_label)"
fi

DIST_DIR="$ROOT/dist/macos"
if [[ "$ARCH" == universal ]]; then
	DIST_DIR="$ROOT/dist/macos-universal"
	[[ ! -e "$DIST_DIR" && ! -L "$DIST_DIR" ]] || exit 1
fi
DMG_STAGING="$DIST_DIR/dmg-staging"
BINARY_STAGE=""
trap 'rm -rf "$DMG_STAGING"; if [[ -n "$BINARY_STAGE" ]]; then rm -rf "$BINARY_STAGE"; fi' EXIT
APP_PATH="$DIST_DIR/$APP_NAME.app"
CONTENTS_DIR="$APP_PATH/Contents"
MACOS_DIR="$CONTENTS_DIR/MacOS"
RESOURCES_DIR="$CONTENTS_DIR/Resources"
ZIP_PATH="$DIST_DIR/entropy-v$VERSION-macos-$ARCH.app.zip"
DMG_PATH="$DIST_DIR/entropy-v$VERSION-macos-$ARCH.dmg"

sign_app_bundle() {
	if ! command -v plutil >/dev/null 2>&1; then
		echo "plutil not found; skipped Info.plist validation"
	else
		plutil -lint "$CONTENTS_DIR/Info.plist"
	fi

	if ! command -v codesign >/dev/null 2>&1; then
        [[ "$REQUIRE_STABLE_SIGNING" != 1 ]] || { echo 'codesign is required' >&2; exit 1; }
		echo "codesign not found; skipped app bundle signing"
		return
	fi

	local codesign_args=(--force --sign "$CODESIGN_IDENTITY")
    codesign_args+=(--timestamp=none)
    if [[ "$CODESIGN_IDENTITY" != "-" ]]; then
        : "${CODESIGN_KEYCHAIN:?Set the temporary signing keychain}"
        codesign_args+=(--keychain "$CODESIGN_KEYCHAIN" --options runtime
            --identifier "$BUNDLE_ID" --requirements
            "$(macos_stable_designated_requirement "$MACOS_RELEASE_CERTIFICATE_SHA1" "$BUNDLE_ID")")
        codesign "${codesign_args[@]}" "$MACOS_DIR/entropy"
        macos_verify_stable_signature "$MACOS_DIR/entropy" "$MACOS_RELEASE_CERTIFICATE_SHA1" "$BUNDLE_ID"
    fi
    codesign "${codesign_args[@]}" "$APP_PATH"
    codesign --verify --strict "$APP_PATH"
    if [[ "$CODESIGN_IDENTITY" != "-" ]]; then
        macos_verify_stable_signature "$APP_PATH" "$MACOS_RELEASE_CERTIFICATE_SHA1" "$BUNDLE_ID"
    fi
}

create_dmg_with_retries() {
	local max_attempts=3
	local attempt=1
	local status=1

	while ((attempt <= max_attempts)); do
		rm -f "$DMG_PATH"
		if hdiutil create \
			-volname "$APP_NAME" \
			-srcfolder "$DMG_STAGING" \
			-ov \
			-format UDZO \
			"$DMG_PATH" >/dev/null; then
			echo "Built $DMG_PATH"
			return 0
        else
            status=$?
        fi

		if ((attempt == max_attempts)); then
			echo "hdiutil create failed after $max_attempts attempts" >&2
			return "$status"
		fi

		echo "hdiutil create failed (attempt $attempt/$max_attempts); retrying" >&2
		sleep "$((attempt * 2))"
		attempt=$((attempt + 1))
	done

	return "$status"
}

verify_dmg_with_retries() {
	local max_attempts=3
	local attempt=1
	local status=1

	while ((attempt <= max_attempts)); do
		if hdiutil verify "$DMG_PATH" >/dev/null; then
			return 0
		else
			status=$?
		fi

		if ((attempt == max_attempts)); then
			echo "hdiutil verify failed after $max_attempts attempts" >&2
			return "$status"
		fi

		echo "hdiutil verify failed (attempt $attempt/$max_attempts); retrying" >&2
		sleep "$((attempt * 2))"
		attempt=$((attempt + 1))
	done

	return "$status"
}

if [[ -n "$FROM_BINARY" ]]; then
    BIN="$(cd "$(dirname "$FROM_BINARY")" && pwd)/$(basename "$FROM_BINARY")"
fi
cd "$ROOT"
if [[ -z "$FROM_BINARY" && "${SKIP_BUILD:-0}" != 1 ]]; then cargo build "${BUILD_ARGS[@]}"; fi
[[ -x "$BIN" ]] || { echo 'Prebuilt binary is missing' >&2; exit 1; }

if [[ -n "$FROM_BINARY" ]]; then
    CHECKPOINT_SHA="$3"
    "$ROOT/scripts/verify_sha256.sh" "$BIN" "$CHECKPOINT_SHA"
else
    CHECKPOINT_SHA="$(shasum -a 256 < "$BIN")"
    CHECKPOINT_SHA="${CHECKPOINT_SHA%% *}"
fi
validate_binary_arch "$BIN"
echo "macOS executable: $BIN (SHA-256 $CHECKPOINT_SHA)"

# The input can be an executable inside the old .app. Stage it before
# replacing that bundle and verify the exact bytes that will be signed.
mkdir -p "$DIST_DIR"
BINARY_STAGE="$(mktemp -d "$DIST_DIR/.binary.XXXXXX")"
cp "$BIN" "$BINARY_STAGE/entropy"
"$ROOT/scripts/verify_sha256.sh" "$BINARY_STAGE/entropy" "$CHECKPOINT_SHA"

rm -rf "$APP_PATH" "$ZIP_PATH" "$DMG_PATH"
mkdir -p "$MACOS_DIR" "$RESOURCES_DIR"

mv "$BINARY_STAGE/entropy" "$MACOS_DIR/entropy"
chmod 755 "$MACOS_DIR/entropy"
chmod 755 "$APP_PATH" "$CONTENTS_DIR" "$MACOS_DIR" "$RESOURCES_DIR"

ICON_PLIST=""
if [[ -f "$ROOT/assets/entropy.icns" ]]; then
	cp "$ROOT/assets/entropy.icns" "$RESOURCES_DIR/entropy.icns"
	ICON_PLIST='
    <key>CFBundleIconFile</key>
    <string>entropy</string>'
fi

cat >"$CONTENTS_DIR/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleDisplayName</key>
    <string>$APP_NAME</string>
    <key>CFBundleExecutable</key>
    <string>entropy</string>
    <key>CFBundleIdentifier</key>
    <string>$BUNDLE_ID</string>$ICON_PLIST
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>$APP_NAME</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.utilities</string>
    <key>CFBundleShortVersionString</key>
    <string>$VERSION</string>
    <key>CFBundleVersion</key>
    <string>$VERSION</string>
    <key>LSMinimumSystemVersion</key>
    <string>$MACOSX_DEPLOYMENT_TARGET</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSInputMonitoringUsageDescription</key>
    <string>Entropy needs Input Monitoring access to configure Bluetooth keyboards through HID.</string>
</dict>
</plist>
PLIST
chmod 644 "$CONTENTS_DIR/Info.plist"
if [[ -f "$RESOURCES_DIR/entropy.icns" ]]; then chmod 644 "$RESOURCES_DIR/entropy.icns"; fi

sign_app_bundle

if command -v ditto >/dev/null 2>&1; then
	ditto -c -k --sequesterRsrc --keepParent "$APP_PATH" "$ZIP_PATH"
else
	(cd "$DIST_DIR" && zip -qry "$(basename "$ZIP_PATH")" "$APP_NAME.app")
fi

if command -v hdiutil >/dev/null 2>&1; then
    rm -rf "$DMG_STAGING"
    mkdir -p "$DMG_STAGING"
    chmod 755 "$DMG_STAGING"
    ditto "$APP_PATH" "$DMG_STAGING/$APP_NAME.app"
    ln -s /Applications "$DMG_STAGING/Applications"
	create_dmg_with_retries
	verify_dmg_with_retries
else
	echo "hdiutil not found; skipped DMG build"
fi

echo "Built $APP_PATH"
echo "Built $ZIP_PATH"
