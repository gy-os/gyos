#!/bin/bash
# Promote the latest tested ~dev package pair from trixie-dev to stable trixie without recompiling.
set -euo pipefail

project=$(realpath -- "${1:?Usage: promote-dev.sh <project-dir> <cache-dir> [dev-version] [target-version]}")
cache=$(realpath -m -- "${2:?Usage: promote-dev.sh <project-dir> <cache-dir> [dev-version] [target-version]}")
dev_ver=${3:-}
target_ver=${4:-}

repo_dir="$cache/repo"
dev_pool="$repo_dir/pool/trixie-dev/g/gyos"
[[ -d $dev_pool ]] || { echo "No dev pool directory found at $dev_pool" >&2; exit 1; }

if [[ -z $dev_ver ]]; then
    while IFS= read -r deb_file; do
        base=$(basename -- "$deb_file")
        cand=${base#gyos-shell_}
        cand=${cand%_amd64.deb}
        if [[ -z $dev_ver ]] || dpkg --compare-versions "$cand" gt "$dev_ver"; then
            dev_ver=$cand
        fi
    done < <(find "$dev_pool" -maxdepth 1 -type f -name 'gyos-shell_*_amd64.deb')
fi

[[ -n $dev_ver ]] || { echo "No gyos-shell dev package found in $dev_pool" >&2; exit 1; }

if [[ -z $target_ver ]]; then
    target_ver=${dev_ver%%~*}
fi
[[ $target_ver =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || {
    echo "Promoted version must be clean MAJOR.MINOR.PATCH, got '$target_ver' from '$dev_ver'" >&2
    exit 1
}

src_shell="$dev_pool/gyos-shell_${dev_ver}_amd64.deb"
src_desktop="$dev_pool/gyos-desktop_${dev_ver}_amd64.deb"
[[ -f $src_shell ]] || { echo "Missing dev package: $src_shell" >&2; exit 1; }
[[ -f $src_desktop ]] || { echo "Missing dev package: $src_desktop" >&2; exit 1; }

work=$(mktemp -d "$cache/cargo-target/promote.XXXXXXXX")
trap 'rm -rf --one-file-system -- "$work"' EXIT

dpkg-deb -R "$src_shell" "$work/shell"
sed -i -E "s|^Version: .*|Version: $target_ver|" "$work/shell/DEBIAN/control"
dpkg-deb --root-owner-group --build "$work/shell" "$cache/cargo-target/gyos-shell-$target_ver-amd64.deb"

dpkg-deb -R "$src_desktop" "$work/desktop"
sed -i -E \
    -e "s|^Version: .*|Version: $target_ver|" \
    -e "s|gyos-shell \(= [^)]+\)|gyos-shell (= $target_ver)|" \
    "$work/desktop/DEBIAN/control"

if [[ -d "$work/desktop/usr/share/gyos" ]]; then
    cat > "$work/desktop/usr/share/gyos/os-release" <<EOF
NAME=GYos
PRETTY_NAME="GYos $target_ver"
ID=gyos
ID_LIKE=debian
IMAGE_ID=gyos
VERSION="$target_ver"
VERSION_ID="$target_ver"
VERSION_CODENAME=trixie
EOF
    printf 'GYos %s \\n \\l\n' "$target_ver" > "$work/desktop/usr/share/gyos/issue"
fi

dpkg-deb --root-owner-group --build "$work/desktop" "$cache/cargo-target/gyos-desktop-$target_ver-amd64.deb"

bash "$project/scripts/linux/build-repo.sh" --suite trixie --version "$target_ver" "$project" "$cache"
echo "PROMOTED $dev_ver -> $target_ver"
