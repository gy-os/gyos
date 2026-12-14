#!/bin/bash
set -euo pipefail
cd "$1"
cache="$2"
export PATH="$HOME/.cargo/bin:$PATH" CARGO_TARGET_DIR="$cache/cargo-target"
mkdir -p "$cache/build"
work=$(mktemp -d "$cache/build/preview.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
export GYOS_PREVIEW="$PWD/.artifacts/preview" GSETTINGS_SCHEMA_DIR="$work/schemas" GSETTINGS_BACKEND=memory GSK_RENDERER=cairo GTK_A11Y=none
mkdir -p "$GYOS_PREVIEW" "$GSETTINGS_SCHEMA_DIR" "$work/icons/hicolor/scalable/apps"
export XDG_DATA_DIRS="$work:/usr/local/share:/usr/share"
cp crates/gyos-shell/data/*.svg "$work/icons/hicolor/scalable/apps"
cp crates/gyos-shell/data/*xml "$GSETTINGS_SCHEMA_DIR"
glib-compile-schemas --strict "$GSETTINGS_SCHEMA_DIR"
mkdir -p "$work/applications"
cp crates/gyos-shell/data/*.desktop "$work/applications"
# Resolve desktop entries on a development host without installing guest applications.
mkdir -p "$work/bin"
for exe in thunar gyos-apps mousepad xfce4-terminal pkexec systemctl labwc swaylock; do
    ln -sf /usr/bin/false "$work/bin/$exe"
done
export PATH="$work/bin:$PATH"
cargo test --locked --bin gyos-shell --bin gyos-apps preview -- --ignored --nocapture
