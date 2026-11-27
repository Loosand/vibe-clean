#!/bin/zsh
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
APP="$ROOT/vibeclean.app"
BIN="$ROOT/target/release/vibeclean-desktop"
ICONS_SRC="$ROOT/../assets/icons"

if [[ ! -f "$BIN" ]]; then
  echo "Building release binary..."
  (cd "$ROOT" && cargo build --release)
fi

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/icons"

cp "$BIN" "$APP/Contents/MacOS/vibeclean-desktop"
cp "$ICONS_SRC"/*.png "$APP/Contents/Resources/icons/"

# Build native macOS AppIcon.icns from vibeclean.png
ICONSET="$ROOT/target/AppIcon.iconset"
rm -rf "$ICONSET"
mkdir -p "$ICONSET"
SRC_PNG="$ICONS_SRC/vibeclean.png"
if [[ -f "$SRC_PNG" ]]; then
  sips -z 16 16     "$SRC_PNG" --out "$ICONSET/icon_16x16.png" >/dev/null
  sips -z 32 32     "$SRC_PNG" --out "$ICONSET/icon_16x16@2x.png" >/dev/null
  sips -z 32 32     "$SRC_PNG" --out "$ICONSET/icon_32x32.png" >/dev/null
  sips -z 64 64     "$SRC_PNG" --out "$ICONSET/icon_32x32@2x.png" >/dev/null
  sips -z 128 128   "$SRC_PNG" --out "$ICONSET/icon_128x128.png" >/dev/null
  sips -z 256 256   "$SRC_PNG" --out "$ICONSET/icon_128x128@2x.png" >/dev/null
  iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns" 2>/dev/null || true
  rm -rf "$ICONSET"
fi

cat > "$APP/Contents/Info.plist" <<'PLIST'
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
  <string>0.1.0</string>
  <key>CFBundleShortVersionString</key>
  <string>0.1.0</string>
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
