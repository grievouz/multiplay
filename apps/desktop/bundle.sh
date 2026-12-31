#!/bin/sh
# Builds target/multiplay.app.
set -eu
cd "$(dirname "$0")/../.."

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' apps/desktop/Cargo.toml | head -1)

cargo build --release --locked -p multiplay-desktop

app=target/multiplay.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/multiplay-desktop "$app/Contents/MacOS/multiplay"
cp apps/desktop/fonts/OFL.txt "$app/Contents/Resources/Familjen Grotesk License.txt"

icons=target/multiplay.iconset
rm -rf "$icons"
mkdir "$icons"
for size in 16 32 128 256 512; do
    double=$((size * 2))
    sips -z "$size" "$size" apps/desktop/icon.png --out "$icons/icon_${size}x$size.png" >/dev/null
    sips -z "$double" "$double" apps/desktop/icon.png --out "$icons/icon_${size}x$size@2x.png" >/dev/null
done
iconutil -c icns -o "$app/Contents/Resources/multiplay.icns" "$icons"
rm -r "$icons"

cat >"$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key><string>io.github.grievouz.multiplay</string>
    <key>CFBundleName</key><string>multiplay</string>
    <key>CFBundleExecutable</key><string>multiplay</string>
    <key>CFBundleIconFile</key><string>multiplay</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$VERSION</string>
    <key>CFBundleVersion</key><string>$VERSION</string>
    <key>LSMinimumSystemVersion</key><string>15.0</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.entertainment</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
</dict>
</plist>
PLIST

codesign --force --sign - "$app"
echo "built $app $VERSION"
