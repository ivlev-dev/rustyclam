#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -lt 4 ]; then
  echo "usage: $0 <staging_dir> <output_dir> <version> <arch>" >&2
  exit 1
fi

STAGING="$1"
OUTPUT="$2"
VERSION="$3"
ARCH="$4"

APP_NAME="RustyClam"
APP_BUNDLE="${APP_NAME}.app"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

mkdir -p "$WORK/dmgroot" "$OUTPUT"
APP_DIR="$WORK/dmgroot/${APP_BUNDLE}"
CONTENTS="$APP_DIR/Contents"
MACOS_DIR="$CONTENTS/MacOS"
RESOURCES="$CONTENTS/Resources"

mkdir -p "$MACOS_DIR/lib/rustyclam" "$RESOURCES"
install -m 0755 "$STAGING/rustyclam" "$MACOS_DIR/rustyclam"
install -m 0755 "$STAGING/rustyclamd" "$MACOS_DIR/rustyclamd"
cp -a "$STAGING/lib/"*.dylib "$MACOS_DIR/lib/rustyclam/"
if [ -f "$STAGING/freshclam" ]; then
  install -m 0755 "$STAGING/freshclam" "$MACOS_DIR/lib/rustyclam/freshclam"
fi
if [ -d "$STAGING/certs" ]; then
  cp -R "$STAGING/certs" "$MACOS_DIR/lib/rustyclam/certs"
fi

if [ -f "$STAGING/README.md" ]; then
  cp "$STAGING/README.md" "$RESOURCES/README.md"
fi
for license in LICENSE LICENSE-PROTOCOL LICENSE-APP OFL.txt; do
  if [ -f "$STAGING/$license" ]; then
    cp "$STAGING/$license" "$RESOURCES/$license"
  fi
done

cat > "$CONTENTS/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>ru</string>
    <key>CFBundleExecutable</key>
    <string>rustyclam</string>
    <key>CFBundleIdentifier</key>
    <string>org.rustyclam.RustyClam</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>RustyClam</string>
    <key>CFBundleDisplayName</key>
    <string>RustyClam</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${VERSION}</string>
    <key>CFBundleVersion</key>
    <string>${VERSION}</string>
    <key>LSMinimumSystemVersion</key>
    <string>12.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSPrincipalClass</key>
    <string>NSApplication</string>
</dict>
</plist>
PLIST

ln -s /Applications "$WORK/dmgroot/Applications"

codesign --force --deep --sign - "$APP_DIR" >/dev/null 2>&1 || true

OUT_FILE="$OUTPUT/RustyClam-${VERSION}-macos-${ARCH}.dmg"
rm -f "$OUT_FILE"
hdiutil create -volname "RustyClam ${VERSION}" -srcfolder "$WORK/dmgroot" -ov -format UDZO "$OUT_FILE" >/dev/null
echo "$OUT_FILE"
