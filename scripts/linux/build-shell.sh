#!/bin/bash
set -euo pipefail

project=$(realpath -- "$1")
cache=$(realpath -m -- "$2")
[[ $EUID -ne 0 ]] || { echo 'Build the desktop shell as the regular WSL user.' >&2; exit 1; }
ancestor=$cache
while [[ ! -d $ancestor ]]; do
    ancestor=$(dirname -- "$ancestor")
done
[[ $(stat -f -c %T -- "$ancestor") == ext2/ext3 ]] ||
    { echo 'Cargo artifacts require the native WSL filesystem.' >&2; exit 1; }

if [[ -x $HOME/.cargo/bin/cargo ]]; then
    export PATH="$HOME/.cargo/bin:$PATH"
fi
export CARGO_TARGET_DIR="$cache/cargo-target"
mkdir -p -- "$CARGO_TARGET_DIR"
cd -- "$project"
cargo build --locked --release -p gyos-shell

version=${3:-$(< VERSION)}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+(~[a-z0-9.+~-]+)?$ ]] || {
    echo "Invalid version: $version" >&2
    exit 1
}
staging=$(mktemp -d "$CARGO_TARGET_DIR/package.XXXXXXXX")
trap 'rm -rf --one-file-system -- "$staging"' EXIT
umask 022
mkdir -p "$staging/root/DEBIAN"
install -Dm755 "$CARGO_TARGET_DIR/release/gyos-shell" "$staging/root/usr/bin/gyos-shell"
install -Dm755 "$CARGO_TARGET_DIR/release/gyos-apps" "$staging/root/usr/bin/gyos-apps"
install -Dm755 "$CARGO_TARGET_DIR/release/gyos-network" "$staging/root/usr/libexec/gyos-network"
install -Dm755 "$CARGO_TARGET_DIR/release/gyos-greeter-ui" "$staging/root/usr/bin/gyos-greeter-ui"
install -Dm644 -t "$staging/root/usr/share/icons/hicolor/scalable/apps" crates/gyos-shell/data/*.svg
install -Dm644 -t "$staging/root/usr/share/applications" crates/gyos-shell/data/*.desktop
install -Dm644 -t "$staging/root/usr/share/glib-2.0/schemas" crates/gyos-shell/data/*.gschema.xml
install -Dm644 LICENSE "$staging/root/usr/share/doc/gyos-shell/copyright"
cat > "$staging/root/DEBIAN/control" <<EOF
Package: gyos-shell
Version: $version
Architecture: amd64
Maintainer: GYos contributors
Section: x11
Priority: optional
Depends: libc6, libgcc-s1, libgtk-4-1, libgtk4-layer-shell0, adwaita-icon-theme, librsvg2-common, sway-notification-center, wireplumber, pulseaudio-utils, pavucontrol, wlr-randr, swaylock, thunar, xfce4-terminal, mousepad, usbutils, pciutils, xdg-user-dirs, coreutils, hostname, procps, util-linux, dconf-gsettings-backend, gsettings-desktop-schemas, libglib2.0-bin, desktop-file-utils, apt, pkexec, flatpak
Description: GYos desktop shell, greeter, and system applications
 Native GTK4 desktop shell, greeter, mixer, and system tools for the GYos labwc session.
EOF
dpkg-deb --root-owner-group --build "$staging/root" "$staging/gyos-shell.deb"
mv -fT -- "$staging/gyos-shell.deb" "$CARGO_TARGET_DIR/gyos-shell-$version-amd64.deb"
