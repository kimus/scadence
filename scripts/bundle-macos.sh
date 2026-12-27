#!/usr/bin/env bash
set -euo pipefail

# Assemble a local app from the Cargo release build. Set CARGO_TARGET_DIR for custom build locations.
cd "$(dirname "$0")/.."
target=${CARGO_TARGET_DIR:-target}
app="$target/Scadence.app/Contents"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
iconset="$tmp/Scadence.iconset"
mkdir -p "$iconset" "$app/MacOS" "$app/Resources"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" crates/app/assets/scadence.png --out "$iconset/icon_${size}x${size}.png" >/dev/null
    sips -z "$((size * 2))" "$((size * 2))" crates/app/assets/scadence.png --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns -o "$app/Resources/Scadence.icns" "$iconset"
cp "$target/release/scadence" "$app/MacOS/Scadence"
cp crates/app/assets/Info.plist "$app/Info.plist"
version=$(cargo metadata --locked --no-deps --format-version 1 | python3 -c \
    'import json, sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "scadence"))')
/usr/libexec/PlistBuddy -c "Add :CFBundleShortVersionString string $version" \
    -c "Add :CFBundleVersion string $version" "$app/Info.plist"
codesign --force --sign - "${app%/Contents}"
printf '%s\n' "${app%/Contents}"
