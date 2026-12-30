#!/bin/bash
# Construye dist/starbish-browser_1.8.0_amd64.deb desde el binario release.
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION=1.8.0
ROOT="dist/deb-root"
rm -rf "$ROOT"
mkdir -p "$ROOT/usr/bin" "$ROOT/usr/share/applications" \
  "$ROOT/usr/share/icons/hicolor/scalable/apps" \
  "$ROOT/usr/share/icons/hicolor/256x256/apps" \
  "$ROOT/usr/share/icons/hicolor/128x128/apps" \
  "$ROOT/usr/share/icons/hicolor/64x64/apps" \
  "$ROOT/usr/share/icons/hicolor/32x32/apps" \
  "$ROOT/usr/share/icons/hicolor/16x16/apps" \
  "$ROOT/DEBIAN"
install -m755 target/release/starbish-browser "$ROOT/usr/bin/starbish-browser"
install -m644 packaging/starbish-browser.desktop "$ROOT/usr/share/applications/"
install -m644 assets/starbish-mark.svg "$ROOT/usr/share/icons/hicolor/scalable/apps/starbish-browser.svg"
install -m644 assets/icon-256.png "$ROOT/usr/share/icons/hicolor/256x256/apps/starbish-browser.png"
install -m644 assets/icon-128.png "$ROOT/usr/share/icons/hicolor/128x128/apps/starbish-browser.png"
install -m644 assets/icon-64.png "$ROOT/usr/share/icons/hicolor/64x64/apps/starbish-browser.png"
install -m644 assets/icon-32.png "$ROOT/usr/share/icons/hicolor/32x32/apps/starbish-browser.png"
install -m644 assets/icon-16.png "$ROOT/usr/share/icons/hicolor/16x16/apps/starbish-browser.png"
cat > "$ROOT/DEBIAN/control" <<EOF
Package: starbish-browser
Version: $VERSION
Section: web
Priority: optional
Architecture: amd64
Depends: libgtk-4-1 (>= 4.14), libwebkitgtk-6.0-4, librsvg2-2, libsoup-3.0-0, libssl3
Maintainer: drylexx3
Description: Starbish Browser — navegador de privacidad en Rust
 UI Rust nativa (GTK4) + WebKitGTK: sesión amnésica, escudo
 anti-anuncios/rastreadores, buscador Starbish propio y modo
 Microsoft Rewards opcional apagado por defecto. GPL-3.0.
EOF
mkdir -p dist
find "$ROOT" -type d -exec chmod 0755 {} + -exec chmod g-s {} +
dpkg-deb --build --root-owner-group "$ROOT" "dist/starbish-browser_${VERSION}_amd64.deb"
cp target/release/starbish-browser dist/starbish-browser
ls -lh dist/
