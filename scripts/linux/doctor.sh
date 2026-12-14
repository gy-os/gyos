#!/bin/bash
set -euo pipefail

packages=(
    ca-certificates debian-archive-keyring debootstrap dosfstools grub-efi-amd64-bin
    grub-pc-bin libgtk-4-dev libgtk4-layer-shell-dev live-build mtools ovmf pkg-config
    python3 qemu-system-gui qemu-system-x86 qemu-utils
    squashfs-tools xorriso
)
state() { dpkg-query -W -f='${db:Status-Status}' "$1" 2>/dev/null; }
missing=()
for package in "${packages[@]}"; do
    if [[ $(state "$package") != installed ]]; then missing+=("$package"); fi
done
if [[ $1 == --missing ]]; then
    if (("${#missing[@]}")); then printf '%s\n' "${missing[@]}"; fi
    exit 0
fi
# shellcheck source=/dev/null
. /etc/os-release
[[ $ID == debian && $VERSION_CODENAME == trixie && $(dpkg --print-architecture) == amd64 ]] ||
    { echo 'Debian Trixie amd64 is required.' >&2; exit 1; }
[[ $(uname -r) == *WSL2* ]] || { echo 'WSL2 is required.' >&2; exit 1; }
printf '%s\n' "$PRETTY_NAME" "Debian $(cat /etc/debian_version), kernel $(uname -r)" "Project cache $1"
printf '%s logical CPUs\n' "$(nproc)"
free -h
df -h -- "$HOME"
for program in rustc cargo; do
    if command -v "$program" >/dev/null; then
        "$program" --version
    elif [[ -x $HOME/.cargo/bin/$program ]]; then
        "$HOME/.cargo/bin/$program" --version
    fi
done
for program in gcc clang make cmake ninja; do
    if command -v "$program" >/dev/null; then "$program" --version | sed -n '1p'; fi
done
if command -v pkg-config >/dev/null; then
    for module in gtk4 gtk4-layer-shell-0 wayland-client; do
        if pkg-config --exists "$module"; then printf '%s %s\n' "$module" "$(pkg-config --modversion "$module")"; fi
    done
fi
if [[ -r /dev/kvm && -w /dev/kvm ]]; then
    echo 'The KVM device is accessible. QEMU will probe it at startup.'
else
    echo 'The current user cannot access KVM. QEMU will use TCG.'
fi
if (("${#missing[@]}")); then
    printf 'Missing Debian package %s\n' "${missing[@]}" >&2
    exit 1
fi
dpkg-query -W "${packages[@]}"
echo 'Debian graphics package candidates'
apt-cache policy labwc xwayland libgtk-4-dev libgtk4-layer-shell-dev libwayland-dev libgl1-mesa-dri
