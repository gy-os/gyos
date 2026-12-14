#!/bin/bash
set -euo pipefail

project=$(realpath -- "$1")
cache_base=$(realpath -m -- "$2")
version=$(<"$project/VERSION")
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
[[ $EUID -eq 0 ]] || { echo 'live-build requires root in Debian WSL.' >&2; exit 1; }
[[ $(stat -f -c %T -- "$(dirname -- "$cache_base")") == ext2/ext3 ]] ||
    { echo "The build cache must be on the native WSL filesystem. Got $cache_base." >&2; exit 1; }

umask 022
mkdir -p -- "$cache_base/build"
build_root="$cache_base/build"
[[ $(realpath -- "$build_root") == "$build_root" && ! -L $build_root/live ]] ||
    { echo 'Unexpected build cache path.' >&2; exit 1; }
exec 9>"$build_root/.lock"
flock -n 9 || { echo 'Another GYos build or cleanup is running.' >&2; exit 1; }

log=$(mktemp "$build_root/build.XXXXXXXX.log")
chmod 0644 "$log"
exec > >(tee -a "$log") 2>&1
echo "Build log $log"
mkdir -p -- "$build_root/live"
cd -- "$build_root/live"
if [[ -f config/common ]]; then
    lb clean
fi
# live-build stores its bootstrap and package cache separately from configuration.
snapshot=$(mktemp -d "$build_root/config.XXXXXXXX")
trap 'rm -rf --one-file-system -- "$snapshot"' EXIT
cp -R -- "$project/config/live/." "$snapshot/"
# Windows mounts can report every project file as executable and writable.
find "$snapshot" -mindepth 1 -type d -exec chmod 0755 {} +
find "$snapshot" -type f -exec chmod 0644 {} +
chmod 0755 "$snapshot/auto/config" "$snapshot/config/hooks/live/"*.hook.chroot
rm -rf --one-file-system -- auto config
cp -R -- "$snapshot/." .
shell_package="$cache_base/cargo-target/gyos-shell-$version-amd64.deb"
desktop_package="$cache_base/cargo-target/gyos-desktop-$version-amd64.deb"
install -Dm644 -- "$shell_package" "config/packages.chroot/gyos-shell_${version}_amd64.deb"
install -Dm644 -- "$desktop_package" "config/packages.chroot/gyos-desktop_${version}_amd64.deb"
lb config
lb build
test -s gyos-amd64.hybrid.iso
test -s gyos-amd64.packages
grep -Fqx "$(printf 'gyos-shell\t%s' "$version")" gyos-amd64.packages ||
    { echo "The live image is missing gyos-shell $version." >&2; exit 1; }
grep -Fqx "$(printf 'gyos-desktop\t%s' "$version")" gyos-amd64.packages ||
    { echo "The live image is missing gyos-desktop $version." >&2; exit 1; }
for package in sway-notification-center pipewire pipewire-pulse wireplumber librsvg2-common xarchiver desktop-file-utils calamares gtkgreet sudo polkitd pkexec mate-polkit flatpak xdg-desktop-portal xdg-desktop-portal-gtk apt-utils nftables zram-tools wl-clipboard slurp gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-pipewire libspa-0.2-bluetooth mesa-va-drivers fonts-noto-core fonts-wqy-microhei thunar thunar-archive-plugin gvfs xfce4-terminal mousepad pavucontrol pulseaudio-utils wlr-randr swaylock xdg-user-dirs usbutils pciutils grub-pc-bin grub-efi-amd64-bin grub2-common efibootmgr locales tzdata keyboard-configuration; do
    grep -Eq "^$package(:amd64)?[[:space:]]" gyos-amd64.packages ||
        { echo "Missing desktop package: $package" >&2; exit 1; }
done
xorriso -indev gyos-amd64.hybrid.iso -report_el_torito plain > "$snapshot/boot.txt" 2>&1
grep -Eq 'El Torito boot img.*BIOS' "$snapshot/boot.txt"
grep -Eq 'El Torito boot img.*UEFI' "$snapshot/boot.txt"

digest=$(sha256sum gyos-amd64.hybrid.iso | cut -d ' ' -f 1)
name="gyos-$version-amd64"
destination="$project/releases/$version"
mkdir -p -- "$destination"
stage=$(mktemp -d "$destination/.build.XXXXXXXX")
trap 'rm -rf --one-file-system -- "$snapshot" "$stage"' EXIT
chmod 0755 "$stage"
cp -- gyos-amd64.hybrid.iso "$stage/$name.iso"
cp -- gyos-amd64.packages "$stage/$name.packages"
cp -- "$snapshot/boot.txt" "$stage/el-torito.txt"
cp -- "$log" "$stage/build.log"
printf '%s  %s.iso\n' "$digest" "$name" > "$stage/SHA256SUMS"
(cd -- "$stage"; sha256sum --check SHA256SUMS)
final="$destination/$digest"
if [[ -d $final ]]; then
    (cd -- "$final"; sha256sum --check SHA256SUMS)
else
    mv -T -- "$stage" "$final"
fi
echo "ISO: $final/$name.iso"
