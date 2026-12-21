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
install -m 0644 packaging/frame-rust.desktop "$PKG_ROOT/usr/share/applications/wallpaper-rust.desktop"
install -m 0644 packaging/frame-rust-autostart.desktop "$PKG_ROOT/etc/xdg/autostart/frame-rust.desktop"
install -m 0644 packaging/frame-rust.png "$PKG_ROOT/usr/share/icons/hicolor/256x256/apps/wallpaper-rust.png"
install -m 0644 packaging/frame-rust.png "$PKG_ROOT/usr/share/icons/hicolor/256x256/apps/frame-rust.png"

if [ -d "extensions/gnome-shell" ]; then
    EXT_DIR="$PKG_ROOT/usr/share/gnome-shell/extensions/frame-rust@aliumutidiz.github.io"
    mkdir -p "$EXT_DIR"
    install -m 0644 extensions/gnome-shell/metadata.json "$EXT_DIR/metadata.json"
    install -m 0644 extensions/gnome-shell/extension.js "$EXT_DIR/extension.js"
fi

cat > "$PKG_ROOT/DEBIAN/control" <<EOF
Package: wallpaper-rust
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${ARCH}
Conflicts: frame-rust
Replaces: frame-rust
Provides: frame-rust
Depends: libmpv2 | libmpv1, libwebkit2gtk-4.1-0, libgtk-3-0, libpipewire-0.3-0
Recommends: ffmpeg, playerctl
Maintainer: Wallpaper Rust contributors
Description: Hardware-accelerated live wallpaper engine for Linux
 Supports Scene, Video, Web, Live2D, and Application wallpapers across
 Wayland (wlr-layer-shell), GNOME Shell, and X11.
EOF

cat > "$PKG_ROOT/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q /usr/share/applications || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -f -t -q /usr/share/icons/hicolor || true
EOF
chmod 0755 "$PKG_ROOT/DEBIAN/postinst"

dpkg-deb --build --root-owner-group "$PKG_ROOT" "$DEB_PATH"
echo "==> Built: $DEB_PATH"
