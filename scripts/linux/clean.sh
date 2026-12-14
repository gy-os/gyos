#!/bin/bash
set -euo pipefail

[[ $EUID -eq 0 ]] || { echo 'Cleaning the build cache requires root.' >&2; exit 1; }
cache=$(realpath -m -- "$2")
[[ $cache == */.cache/gyos && -d $cache/build ]] || exit 0
[[ $(stat -f -c %T -- "$cache/build") == ext2/ext3 ]] ||
    { echo 'The build cache must be on the native WSL filesystem.' >&2; exit 1; }
build_root=$(realpath -- "$cache/build")
[[ $build_root == "$cache/build" ]] || { echo 'Unexpected build cache path.' >&2; exit 1; }
exec 9>"$build_root/.lock"
flock -n 9 || { echo 'Another GYos build or cleanup is running.' >&2; exit 1; }
if [[ -d $build_root/live ]]; then
    [[ ! -L $build_root/live ]] || { echo 'Unexpected live-build path.' >&2; exit 1; }
    cd -- "$build_root/live"
    if [[ -f config/common ]]; then lb clean --purge; fi
    cd -- "$build_root"
    rm -rf --one-file-system -- "$build_root/live"
fi
find "$build_root" -maxdepth 1 -type f -name 'build.*.log' -delete
find "$build_root" -maxdepth 1 -type d -name 'config.????????' \
    -exec rm -rf --one-file-system -- {} +
echo "Cleaned the build cache and build logs under $build_root"
