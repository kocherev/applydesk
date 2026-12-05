#!/bin/sh
# Package a verified native executable; does not notarize it.
set -eu
cd "$(dirname "$0")/.."
binary=${1:-target/release/applydesk}
[ -x "$binary" ] || { echo "Build ApplyDesk first (cargo build --release --locked)." >&2; exit 1; }
mkdir -p dist
stage="$(mktemp -d "${TMPDIR:-/tmp}/applydesk-package.XXXXXX")"
trap 'rm -rf "$stage"' EXIT HUP INT TERM
app="$stage/ApplyDesk.app"
mkdir -p "$app/Contents/MacOS"
install -m 755 "$binary" "$app/Contents/MacOS/ApplyDesk"
strip -S "$app/Contents/MacOS/ApplyDesk"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
<key>CFBundleExecutable</key><string>ApplyDesk</string>
<key>CFBundleIdentifier</key><string>dev.applydesk.desktop</string>
<key>CFBundleName</key><string>ApplyDesk</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.1.0</string>
<key>CFBundleVersion</key><string>1</string>
<key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
arch="$(lipo -archs "$app/Contents/MacOS/ApplyDesk" | tr ' ' '-')"
out="$PWD/dist/ApplyDesk-macOS-$arch.zip"
ditto -c -k --sequesterRsrc --keepParent "$app" "$out"
printf '%s\n' "$out"
