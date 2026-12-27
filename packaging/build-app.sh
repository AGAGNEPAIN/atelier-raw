#!/bin/sh
# Construit « X Raw Lab.app » pour Apple Silicon et son archive, dans dist/.
set -eu
cd "$(dirname "$0")/.."

target=aarch64-apple-darwin
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
cargo build --release --locked --target "$target"

app="dist/X Raw Lab.app"
rm -rf dist
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "target/$target/release/x-raw-lab" "$app/Contents/MacOS/"
cp packaging/XRawLab.icns "$app/Contents/Resources/"
sed "s/__VERSION__/$version/g" packaging/Info.plist > "$app/Contents/Info.plist"
# Signature locale : sans compte développeur Apple, pas de notarisation.
codesign --force --sign - "$app"
ditto -c -k --keepParent "$app" "dist/X-Raw-Lab-$version-arm64.zip"
echo "$app"
