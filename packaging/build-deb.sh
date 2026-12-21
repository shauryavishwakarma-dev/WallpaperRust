#!/usr/bin/env bash
set -euo pipefail

VERSION="${VERSION:-$(awk -F'"' '/^version =/{print $2; exit}' Cargo.toml)}"
ARCH="$(dpkg --print-architecture 2>/dev/null || echo amd64)"
OUT_DIR="${OUT_DIR:-dist}"
PKG_ROOT="${OUT_DIR}/deb-build"
DEB_PATH="${OUT_DIR}/wallpaper-rust_${VERSION}_${ARCH}.deb"

echo "==> Building release binaries (frame-ui, frame-tools)..."
cargo build --release -p frame-ui -p frame-tools

rm -rf "$PKG_ROOT"
mkdir -p "$PKG_ROOT/DEBIAN" \
         "$PKG_ROOT/usr/bin" \
         "$PKG_ROOT/usr/share/applications" \
         "$PKG_ROOT/etc/xdg/autostart" \
         "$PKG_ROOT/usr/share/icons/hicolor/256x256/apps"

install -m 0755 target/release/frame-ui "$PKG_ROOT/usr/bin/frame-ui"
install -m 0755 target/release/frame-tools "$PKG_ROOT/usr/bin/frame-tools"
install -m 0644 packaging/frame-rust.desktop "$PKG_ROOT/usr/share/applications/frame-rust.desktop"
install -m 0644 packaging/frame-rust-autostart.desktop "$PKG_ROOT/etc/xdg/autostart/frame-rust.desktop"
install -m 0644 packaging/frame-rust.png "$PKG_ROOT/usr/share/icons/hicolor/256x256/apps/frame-rust.png"

if [ -d "extensions/gnome-shell" ]; then
    EXT_DIR="$PKG_ROOT/usr/share/gnome-shell/extensions/frame-rust@aliumutidiz.github.io"
    mkdir -p "$EXT_DIR"
    install -m 0644 extensions/gnome-shell/metadata.json "$EXT_DIR/metadata.json"
    install -m 0644 extensions/gnome-shell/extension.js "$EXT_DIR/extension.js"
fi

cat > "$PKG_ROOT/DEBIAN/control" <<EOF
Package: frame-rust
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${ARCH}
Depends: libmpv2 | libmpv1, libwebkit2gtk-4.1-0, libgtk-3-0, libpipewire-0.3-0
Recommends: ffmpeg, playerctl
Maintainer: frame-rust contributors
Description: Hardware-accelerated live wallpaper engine for Linux
 Supports Scene, Video, Web, Live2D, and Application wallpapers across
 Wayland (wlr-layer-shell), GNOME Shell, and X11.
EOF

dpkg-deb --build --root-owner-group "$PKG_ROOT" "$DEB_PATH"
echo "==> Built: $DEB_PATH"
