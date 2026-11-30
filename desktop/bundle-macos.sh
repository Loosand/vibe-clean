#!/bin/zsh
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
APP="$ROOT/vibeclean.app"
BIN="$ROOT/target/release/vibeclean-desktop"
ICONS_SRC="$ROOT/../assets/icons"
VERSION_FILE="$ROOT/../VERSION"

VERSION="1.3.0"
if [[ -f "$VERSION_FILE" ]]; then
  VERSION="$(tr -d '[:space:]' < "$VERSION_FILE")"
fi

NO_BUILD=0
MAKE_DMG=0
for arg in "$@"; do
  case "$arg" in
    --no-build) NO_BUILD=1 ;;
    --dmg) MAKE_DMG=1 ;;
    *)
      echo "Unknown flag: $arg" >&2
      exit 1
      ;;
  esac
done

if [[ "$NO_BUILD" -eq 0 || ! -f "$BIN" ]]; then
  echo "Building release binary (v$VERSION)..."
  (cd "$ROOT" && cargo build --release)
fi

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/icons"

cp "$BIN" "$APP/Contents/MacOS/vibeclean-desktop"
cp "$ICONS_SRC"/*.png "$APP/Contents/Resources/icons/"

# Build full-resolution native macOS AppIcon.icns from assets/icon-1024.png (fallback vibeclean.png)
ICONSET="$ROOT/target/AppIcon.iconset"
rm -rf "$ICONSET"
mkdir -p "$ICONSET"
SRC_PNG="$ROOT/../assets/icon-1024.png"
if [[ ! -f "$SRC_PNG" ]]; then
  SRC_PNG="$ICONS_SRC/vibeclean.png"
fi
if [[ -f "$SRC_PNG" ]]; then
  sips -z 16 16     "$SRC_PNG" --out "$ICONSET/icon_16x16.png" >/dev/null
  sips -z 32 32     "$SRC_PNG" --out "$ICONSET/icon_16x16@2x.png" >/dev/null
  sips -z 32 32     "$SRC_PNG" --out "$ICONSET/icon_32x32.png" >/dev/null
  sips -z 64 64     "$SRC_PNG" --out "$ICONSET/icon_32x32@2x.png" >/dev/null
  sips -z 128 128   "$SRC_PNG" --out "$ICONSET/icon_128x128.png" >/dev/null
  sips -z 256 256   "$SRC_PNG" --out "$ICONSET/icon_128x128@2x.png" >/dev/null
  sips -z 256 256   "$SRC_PNG" --out "$ICONSET/icon_256x256.png" >/dev/null
  sips -z 512 512   "$SRC_PNG" --out "$ICONSET/icon_256x256@2x.png" >/dev/null
  sips -z 512 512   "$SRC_PNG" --out "$ICONSET/icon_512x512.png" >/dev/null
  sips -z 1024 1024 "$SRC_PNG" --out "$ICONSET/icon_512x512@2x.png" >/dev/null
  iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"
  rm -rf "$ICONSET"
fi

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>vibeclean</string>
  <key>CFBundleDisplayName</key>
  <string>vibeclean</string>
  <key>CFBundleIdentifier</key>
  <string>dev.vibeclean.desktop</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleExecutable</key>
  <string>vibeclean-desktop</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>LSMinimumSystemVersion</key>
  <string>13.0</string>
</dict>
</plist>
PLIST

echo "Bundled: $APP ($(du -sh "$APP" | awk '{print $1}'))"

if [[ "$MAKE_DMG" -eq 1 ]]; then
  DMG_STAGE="$ROOT/target/dmg-stage"
  DMG_OUT="$ROOT/vibeclean-${VERSION}-macos.dmg"
  rm -rf "$DMG_STAGE" "$DMG_OUT"
  mkdir -p "$DMG_STAGE"
  cp -R "$APP" "$DMG_STAGE/vibeclean.app"
  ln -s /Applications "$DMG_STAGE/Applications"
  hdiutil create -volname "vibeclean ${VERSION}" -srcfolder "$DMG_STAGE" -ov -format UDZO "$DMG_OUT" >/dev/null
  rm -rf "$DMG_STAGE"
  echo "DMG created: $DMG_OUT ($(du -sh "$DMG_OUT" | awk '{print $1}'))"
fi
