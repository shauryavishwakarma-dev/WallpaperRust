#!/usr/bin/env bash
set -euo pipefail

VERSION="${VERSION:-2.3.1}"
ARCH="$(uname -m)"
OUT_DIR="${OUT_DIR:-dist}"
mkdir -p "$OUT_DIR"

echo "==> Building release binaries (frame-ui, frame-tools)..."
cargo build --release -p frame-ui -p frame-tools

STAGE="$OUT_DIR/wallpaper-rust-${VERSION}-linux-${ARCH}"
rm -rf "$STAGE"
mkdir -p "$STAGE/usr/bin" \
         "$STAGE/usr/share/applications" \
         "$STAGE/usr/share/icons/hicolor/256x256/apps" \
         "$STAGE/usr/share/gnome-shell/extensions/frame-rust@aliumutidiz.github.io"

install -m 0755 target/release/frame-ui "$STAGE/usr/bin/frame-ui"
install -m 0755 target/release/frame-tools "$STAGE/usr/bin/frame-tools"
install -m 0644 packaging/frame-rust.desktop "$STAGE/usr/share/applications/wallpaper-rust.desktop"
install -m 0644 crates/ui/assets/logo.png "$STAGE/usr/share/icons/hicolor/256x256/apps/wallpaper-rust.png"
install -m 0644 extensions/gnome-shell/metadata.json "$STAGE/usr/share/gnome-shell/extensions/frame-rust@aliumutidiz.github.io/metadata.json"
install -m 0644 extensions/gnome-shell/extension.js "$STAGE/usr/share/gnome-shell/extensions/frame-rust@aliumutidiz.github.io/extension.js"

echo "==> Creating .tar.gz archive..."
tar -C "$OUT_DIR" -czf "$OUT_DIR/wallpaper-rust-${VERSION}-linux-${ARCH}.tar.gz" "$(basename "$STAGE")"

if command -v dpkg-deb >/dev/null 2>&1; then
    echo "==> Creating .deb package..."
    DEB_ARCH="amd64"
    [[ "$ARCH" == "aarch64" ]] && DEB_ARCH="arm64"
    DEB_DIR="$OUT_DIR/deb-pkg"
    rm -rf "$DEB_DIR"
    mkdir -p "$DEB_DIR/DEBIAN"
    cp -a "$STAGE/usr" "$DEB_DIR/usr"
    cat > "$DEB_DIR/DEBIAN/control" <<EOF
Package: wallpaper-rust
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${DEB_ARCH}
Conflicts: frame-rust
Replaces: frame-rust
Provides: frame-rust
Depends: libwebkit2gtk-4.1-0, libgtk-3-0, libvulkan1 | libgl1
Recommends: libmpv2 | libmpv1, libpulse0, playerctl
Maintainer: frame-rust contributors
Description: Hardware-accelerated live wallpaper engine for Linux
 Supports Scene, Video, Web, Live2D, and Application wallpapers across
 Wayland (wlr-layer-shell), GNOME Shell (extension bridge), and X11.
EOF
    dpkg-deb --build "$DEB_DIR" "$OUT_DIR/wallpaper-rust_${VERSION}_${DEB_ARCH}.deb"
fi

if command -v appimagetool >/dev/null 2>&1; then
    echo "==> Creating AppImage..."
    APPDIR="$OUT_DIR/frame-rust.AppDir"
    rm -rf "$APPDIR"
    mkdir -p "$APPDIR/usr"
    cp -a "$STAGE/usr/." "$APPDIR/usr/"
    cp packaging/frame-rust.desktop "$APPDIR/wallpaper-rust.desktop"
    cp crates/ui/assets/logo.png "$APPDIR/wallpaper-rust.png"
    ln -sf usr/bin/frame-ui "$APPDIR/AppRun"
    appimagetool "$APPDIR" "$OUT_DIR/wallpaper-rust-${VERSION}-${ARCH}.AppImage"
fi

echo "==> Done! Artifacts in $OUT_DIR:"
ls -lh "$OUT_DIR"
