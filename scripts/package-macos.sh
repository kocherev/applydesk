#!/bin/sh
# Build a ZIP from a locked release executable on an Apple Silicon Mac.
set -eu
cd "$(dirname "$0")/.."

fail() { echo "$*" >&2; exit 1; }
mode=preview
check_signing() {
    case "${DEVELOPER_ID_APPLICATION:-}" in
        "Developer ID Application: "*) ;;
        *) fail "Set DEVELOPER_ID_APPLICATION to the full Developer ID Application identity; Apple Development cannot distribute this app." ;;
    esac
    if ! security find-identity -v -p codesigning | awk -F '"' -v name="$DEVELOPER_ID_APPLICATION" '
        $2 == name { found=1 } END { exit !found }
    '; then
        fail "The Developer ID Application identity and its private key are not available to codesign on this Mac."
    fi
    [ -n "${NOTARY_PROFILE:-}" ] || fail "Set NOTARY_PROFILE to a configured notarytool Keychain profile name."
    xcrun notarytool --version >/dev/null || fail "Install Xcode command-line tools with notarytool."
}
case "${1:-}" in
    --check-signing)
        [ "$#" -eq 1 ] || fail "Usage: $0 --check-signing"
        check_signing
        printf '%s\n' "Developer ID identity and notarytool are available. Notary profile access will be checked at submission."
        exit 0
        ;;
    --notarize)
        shift
        check_signing
        mode=notarized
        ;;
esac
[ "$#" -le 1 ] || fail "Usage: $0 [--notarize] [release-binary] | $0 --check-signing"
binary=${1:-${CARGO_TARGET_DIR:-target}/release/applydesk}
[ -x "$binary" ] || fail "Build with cargo build --release --locked --features rune/tooling first."
[ "$(uname -m)" = arm64 ] && [ "$(lipo -archs "$binary")" = arm64 ] ||
    fail "Packaging requires an Apple Silicon host and an arm64 executable."
# The bundle ships one executable. Fail here if it starts needing local dylibs.
libraries=$(otool -L "$binary")
printf '%s\n' "$libraries" | awk '
    NR > 1 && $1 !~ "^(/System/Library/|/usr/lib/)" { print "Unbundled dependency: " $1; bad=1 }
    END { exit bad }
' || fail "Bundle the dependency before distributing this executable."
version=$(sed -nE '/^\[package\]$/,/^\[/s/^version *= *"([0-9]+\.[0-9]+\.[0-9]+)"$/\1/p' Cargo.toml)
[ -n "$version" ] || fail "Expected a numeric three-part Cargo package version."

build=3  # Increase for each distributed bundle, including rebuilds of one Cargo version.

mkdir -p dist
stage=$(mktemp -d "$PWD/dist/.stage.XXXXXX")
trap 'rm -rf "$stage"' EXIT
trap 'exit 1' HUP INT TERM
app="$stage/ApplyDesk.app"
contents="$app/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources"
install -m 755 "$binary" "$contents/MacOS/ApplyDesk"
strip -S "$contents/MacOS/ApplyDesk"

iconset="$stage/ApplyDesk.iconset"
mkdir "$iconset"
sips -s format png packaging/ApplyDesk.svg --out "$stage/icon.png" >/dev/null
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" "$stage/icon.png" --out "$iconset/icon_${size}x${size}.png" >/dev/null
    double=$((size * 2))
    sips -z "$double" "$double" "$stage/icon.png" --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$contents/Resources/ApplyDesk.icns"
cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>ApplyDesk</string>
<key>CFBundleIdentifier</key><string>dev.applydesk.desktop</string>
<key>CFBundleName</key><string>ApplyDesk</string>
<key>CFBundleIconFile</key><string>ApplyDesk.icns</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$build</string>
<key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
plutil -lint "$contents/Info.plist"
if [ "$mode" = preview ]; then
    codesign --force --sign - "$app"
else
    codesign --force --options runtime --timestamp --sign "$DEVELOPER_ID_APPLICATION" "$app"
fi
codesign --verify --strict "$app"

archive() { ditto -c -k --sequesterRsrc --keepParent "$app" "$1"; }
if [ "$mode" = notarized ]; then
    archive "$stage/submission.zip"
    xcrun notarytool submit "$stage/submission.zip" --keychain-profile "$NOTARY_PROFILE" \
        --wait --output-format json > "$stage/notary.json"
    cat "$stage/notary.json"
    [ "$(plutil -extract status raw -o - "$stage/notary.json")" = Accepted ] ||
        fail "Apple did not accept this submission. Inspect the submission ID with notarytool log."
    xcrun stapler staple "$app"
fi
name="ApplyDesk-$version-macOS-arm64-$mode.zip"
archive "$stage/$name"
ditto -x -k "$stage/$name" "$stage/extracted"
extracted="$stage/extracted/ApplyDesk.app"
codesign --verify --strict "$extracted"
if [ "$mode" = notarized ]; then
    xcrun stapler validate "$extracted"
    spctl --assess --type execute --verbose=4 "$extracted"
fi
(cd "$stage" && shasum -a 256 "$name" > "$name.sha256")
mv "$stage/$name" "$stage/$name.sha256" dist/
printf '%s\n' "$PWD/dist/$name"
