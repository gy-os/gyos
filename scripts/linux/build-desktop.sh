#!/bin/bash
set -euo pipefail

project=$(realpath -- "${1:?Usage: build-desktop.sh <project-dir> <cache-dir> [version]}")
cache=$(realpath -m -- "${2:?Usage: build-desktop.sh <project-dir> <cache-dir> [version]}")
version=${3:-$(< "$project/VERSION")}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+(~[a-z0-9.+~-]+)?$ ]] || {
    echo "Invalid version: $version" >&2
    exit 1
}

target="$cache/cargo-target"
mkdir -p -- "$target"
staging=$(mktemp -d "$target/desktop.XXXXXXXX")
trap 'rm -rf --one-file-system -- "$staging"' EXIT
umask 022

mkdir -p "$staging/root/DEBIAN" "$staging/root/usr/share/gyos"
cp -R -- "$project/config/desktop/." "$staging/root/"
find "$staging/root" -mindepth 1 -type d -exec chmod 0755 {} +
find "$staging/root" -type f -exec chmod 0644 {} +
for exec_path in \
    "$staging/root/usr/local/bin/"* \
    "$staging/root/usr/local/libexec/"* \
    "$staging/root/etc/xdg/labwc/autostart"; do
    [[ -f $exec_path ]] && chmod 0755 "$exec_path"
done

cat > "$staging/root/usr/share/gyos/os-release" <<EOF
NAME=GYos
PRETTY_NAME="GYos $version"
ID=gyos
ID_LIKE=debian
IMAGE_ID=gyos
VERSION="$version"
VERSION_ID="$version"
VERSION_CODENAME=trixie
EOF
printf 'GYos %s \\n \\l\n' "$version" > "$staging/root/usr/share/gyos/issue"
chmod 0644 "$staging/root/usr/share/gyos/os-release" "$staging/root/usr/share/gyos/issue"

cat > "$staging/root/DEBIAN/control" <<EOF
Package: gyos-desktop
Version: $version
Architecture: amd64
Maintainer: GYos contributors
Section: metapackages
Priority: optional
Depends: gyos-shell (= $version), labwc, greetd, thunar, thunar-archive-plugin, gvfs, xfce4-terminal, mousepad, pavucontrol, pulseaudio-utils, wlr-randr, swaylock, sway-notification-center, pipewire, pipewire-pulse, wireplumber, wl-clipboard, slurp, flatpak, xdg-desktop-portal, xdg-desktop-portal-gtk, mate-polkit, polkitd, pkexec, xdg-user-dirs, usbutils, pciutils, nftables, zram-tools, iproute2, systemd-resolved, iwd, iwgtk
Description: GYos desktop configuration, policies, themes, and APT keyring
 Permanent system defaults, labwc configuration, dark theme, polkit rules,
 and GYos APT repository keyring/sources for GYos installations.
EOF

cat > "$staging/root/DEBIAN/conffiles" <<'EOF'
/etc/apt/sources.list.d/gyos.sources
EOF

cat > "$staging/root/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if [ "$1" = configure ]; then
    if [ -n "${2:-}" ] && [ -d /run ] && [ ! -e /run/live/medium ]; then
        touch /run/reboot-required
    fi
    if [ -r /usr/share/gyos/os-release ]; then
        install -m 0644 /usr/share/gyos/os-release /etc/os-release
    fi
    if [ -r /usr/share/gyos/issue ]; then
        install -m 0644 /usr/share/gyos/issue /etc/issue
    fi
    if command -v glib-compile-schemas >/dev/null 2>&1; then
        glib-compile-schemas /usr/share/glib-2.0/schemas || true
    fi
    if command -v gtk-update-icon-cache >/dev/null 2>&1 && [ -d /usr/share/icons/hicolor ]; then
        gtk-update-icon-cache -f -t /usr/share/icons/hicolor || true
    fi
    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database /usr/share/applications || true
    fi
fi
EOF
chmod 0755 "$staging/root/DEBIAN/postinst"

dpkg-deb --root-owner-group --build "$staging/root" "$staging/gyos-desktop.deb"
mv -fT -- "$staging/gyos-desktop.deb" "$target/gyos-desktop-$version-amd64.deb"
echo "Built $target/gyos-desktop-$version-amd64.deb"
