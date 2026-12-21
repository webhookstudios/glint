#!/usr/bin/env bash
# Builds dist/Glint.app and a universal .dmg on a Mac (Apple Silicon and Intel).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
APP="$ROOT/dist/Glint.app"

for target in aarch64-apple-darwin x86_64-apple-darwin; do
    cargo build --release -p glint --target "$target"
done

rm -rf "$ROOT/dist"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/licenses"
lipo -create -output "$APP/Contents/MacOS/glint" \
    target/aarch64-apple-darwin/release/glint target/x86_64-apple-darwin/release/glint
cp LICENSE "$APP/Contents/Resources/licenses/Glint-MIT.txt"
cp licenses/* "$APP/Contents/Resources/licenses/"

ICONS="$(mktemp -d)/glint.iconset"
mkdir -p "$ICONS"
for size in 16 32 128 256 512; do
    sips -z $size $size packaging/icons/1024x1024.png --out "$ICONS/icon_${size}x${size}.png" >/dev/null
    sips -z $((size * 2)) $((size * 2)) packaging/icons/1024x1024.png --out "$ICONS/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$ICONS" -o "$APP/Contents/Resources/glint.icns"

NEEDS="$(otool -arch all -l "$APP/Contents/MacOS/glint" | awk '
    $1 == "cmd" {kind = $2}
    kind == "LC_BUILD_VERSION" && $1 == "minos" {print $2}
    kind == "LC_VERSION_MIN_MACOSX" && $1 == "version" {print $2}' | sort -t. -k1,1n -k2,2n | tail -1)"
[ -n "$NEEDS" ] || NEEDS="11.0"

cat >"$APP/Contents/Info.plist" <<EOT
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Glint</string>
  <key>CFBundleDisplayName</key><string>Glint</string>
  <key>CFBundleIdentifier</key><string>io.github.webhookstudios.Glint</string>
  <key>CFBundleExecutable</key><string>glint</string>
  <key>CFBundleIconFile</key><string>glint</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION%%-*}</string>
  <key>CFBundleVersion</key><string>${VERSION%%-*}</string>
  <key>LSMinimumSystemVersion</key><string>$NEEDS</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.photography</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key><string>Photo</string>
      <key>CFBundleTypeRole</key><string>Viewer</string>
      <key>LSHandlerRank</key><string>Alternate</string>
      <key>CFBundleTypeExtensions</key>
      <array>
        <string>jpg</string>
        <string>jpeg</string>
        <string>png</string>
        <string>webp</string>
        <string>gif</string>
        <string>tif</string>
        <string>tiff</string>
        <string>heic</string>
        <string>cr2</string>
        <string>cr3</string>
        <string>nef</string>
        <string>arw</string>
        <string>dng</string>
        <string>orf</string>
        <string>rw2</string>
        <string>raf</string>
      </array>
    </dict>
  </array>
</dict></plist>
EOT
plutil -lint "$APP/Contents/Info.plist"
codesign --force --sign - "$APP"

DISK="$(mktemp -d)"
cp -R "$APP" "$DISK/"
ln -s /Applications "$DISK/Applications"
# The finished program is in dist/, so free the build leftovers, and set the image size:
# hdiutil's own guess can be too small ("No space left on device").
[ -z "${CI:-}" ] || rm -rf target
SIZE_MB=$(( $(du -sm "$DISK" | awk '{print $1}') + 64 ))
hdiutil create -volname Glint -srcfolder "$DISK" -size "${SIZE_MB}m" -fs HFS+ -ov -format UDZO \
    "$ROOT/dist/Glint-$VERSION-macos-universal.dmg" >/dev/null
echo "Built dist/Glint-$VERSION-macos-universal.dmg (needs macOS $NEEDS or newer)"
