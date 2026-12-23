#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
app=target/release/NMRemove.app
mkdir -p "$app/Contents/MacOS"
cp target/release/nmremove "$app/Contents/MacOS/"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>NMRemove</string>
  <key>CFBundleIdentifier</key><string>app.nmremove.desktop</string>
  <key>CFBundleExecutable</key><string>nmremove</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
codesign --force --sign - "$app"
