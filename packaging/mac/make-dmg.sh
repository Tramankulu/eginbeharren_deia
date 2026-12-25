#!/usr/bin/env bash
# Crea el .dmg para Mac (Apple Silicon e Intel). Solo funciona en un Mac.
set -euo pipefail
cd "$(dirname "$0")/../.."
VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
export MACOSX_DEPLOYMENT_TARGET=11.0
BIN=eginbeharraren-deia
D=dist/dmg
APP="$D/Eginbeharraren deia.app/Contents"
rm -rf "$D"
mkdir -p "$APP/MacOS" "$APP/Resources/modelos" "$APP/Resources/licencias"

# Un solo programa para los dos procesadores
for t in aarch64-apple-darwin x86_64-apple-darwin; do
  rustup target add "$t"
  cargo build --release --bin "$BIN" --target "$t"
done
lipo -create -output "$APP/MacOS/$BIN" target/{aarch64,x86_64}-apple-darwin/release/"$BIN"

sed "s/@VERSION@/$VERSION/" packaging/mac/Info.plist > "$APP/Info.plist"
cp -r assets/modelos/. "$APP/Resources/modelos/"
cp LICENSE assets/fonts/*.txt "$APP/Resources/licencias/"
I=$(mktemp -d)/icono.iconset
mkdir "$I"
for s in 16 32 128 256 512; do
  sips -z $s $s assets/icon.png --out "$I/icon_${s}x$s.png" > /dev/null
  sips -z $((s * 2)) $((s * 2)) assets/icon.png --out "$I/icon_${s}x$s@2x.png" > /dev/null
done
iconutil -c icns "$I" -o "$APP/Resources/icono.icns"

# Firma sin cuenta de Apple: sin ella los Apple Silicon ni lo abren
codesign --force --sign - "$D/Eginbeharraren deia.app"
codesign --verify --strict "$D/Eginbeharraren deia.app"
ln -s /Applications "$D/Applications"
hdiutil create -quiet -ov -fs HFS+ -format UDZO -volname "Eginbeharraren deia" -srcfolder "$D" "dist/EginbeharrarenDeia-$VERSION-Mac.dmg"
echo "Creado en dist/"
