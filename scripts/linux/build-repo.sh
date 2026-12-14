#!/bin/bash
# Build a multi-suite GPG-signed Debian APT repository tree for GYos packages.
set -euo pipefail

suite=trixie
version=''
out=''

while [[ $# -gt 0 ]]; do
    case "$1" in
        --suite)
            suite=${2:?Missing value for --suite}
            shift 2
            ;;
        --version)
            version=${2:?Missing value for --version}
            shift 2
            ;;
        --repo)
            out=${2:?Missing value for --repo}
            shift 2
            ;;
        --)
            shift
            break
            ;;
        -*)
            echo "Unknown option: $1" >&2
            exit 2
            ;;
        *)
            break
            ;;
    esac
done

project=$(realpath -- "${1:?Usage: build-repo.sh [--suite trixie|trixie-dev] [--version VER] [--repo DIR] <project-dir> <cache-dir> [output-dir]}")
cache=$(realpath -m -- "${2:?Usage: build-repo.sh [--suite trixie|trixie-dev] [--version VER] [--repo DIR] <project-dir> <cache-dir> [output-dir]}")
if [[ -z $out ]]; then
    out=${3:-"$cache/repo"}
fi
out=$(realpath -m -- "$out")

case "$suite" in
    trixie|trixie-dev) ;;
    *)
        echo "Unsupported suite '$suite' (expected trixie or trixie-dev)." >&2
        exit 2
        ;;
esac

if [[ -z $version ]]; then
    version=$(< "$project/VERSION")
fi
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+(~[a-z0-9.+~-]+)?$ ]] || {
    echo "Invalid version: $version" >&2
    exit 1
}

shell_deb="$cache/cargo-target/gyos-shell-$version-amd64.deb"
desktop_deb="$cache/cargo-target/gyos-desktop-$version-amd64.deb"
[[ -f $shell_deb ]] || { echo "Missing built package: $shell_deb. Run build-shell.sh first." >&2; exit 1; }
[[ -f $desktop_deb ]] || { echo "Missing built package: $desktop_deb. Run build-desktop.sh first." >&2; exit 1; }
command -v apt-ftparchive >/dev/null || { echo 'Missing apt-ftparchive (install apt-utils).' >&2; exit 1; }

pool="$out/pool/$suite/g/gyos"
meta="$out/dists/$suite/main/binary-amd64"
mkdir -p -- "$pool" "$meta"
install -Dm644 -- "$shell_deb" "$pool/gyos-shell_${version}_amd64.deb"
install -Dm644 -- "$desktop_deb" "$pool/gyos-desktop_${version}_amd64.deb"

# Offer the familiar virtual name without replacing a distributor's firefox package.
alias_deb="$pool/gyos-firefox-esr_1_all.deb"
if [[ ! -f $alias_deb ]]; then
    alias_dir=$(mktemp -d "$cache/cargo-target/firefox.XXXXXXXX")
    trap 'rm -rf -- "$alias_dir"' EXIT
    mkdir -p "$alias_dir/root/DEBIAN"
    cat > "$alias_dir/root/DEBIAN/control" <<'EOF'
Package: gyos-firefox-esr
Version: 1
Architecture: all
Maintainer: GYos contributors
Section: metapackages
Priority: optional
Provides: firefox
Depends: firefox-esr
Description: Firefox shortcut for Debian's Firefox ESR browser
EOF
    dpkg-deb --root-owner-group --build "$alias_dir/root" "$alias_dir/alias.deb"
    install -m644 "$alias_dir/alias.deb" "$alias_deb"
fi

if [[ -r "$project/config/desktop/usr/share/keyrings/gyos-archive-keyring.gpg" ]]; then
    install -Dm644 -- \
        "$project/config/desktop/usr/share/keyrings/gyos-archive-keyring.gpg" \
        "$out/gyos-archive-keyring.gpg"
fi

gpg_key=${GYOS_REPO_GPG_KEY:-}
if [[ -z $gpg_key && -r "$HOME/.config/gyos/signing-key.id" ]]; then
    gpg_key=$(< "$HOME/.config/gyos/signing-key.id")
    export GNUPGHOME="${GNUPGHOME:-$HOME/.config/gyos/gnupg}"
fi

(
    cd -- "$out"
    apt-ftparchive packages "pool/$suite" > "$meta/Packages"
    gzip -9nc "$meta/Packages" > "$meta/Packages.gz"
    apt-ftparchive \
        -o APT::FTPArchive::Release::Origin=GYos \
        -o APT::FTPArchive::Release::Label=GYos \
        -o "APT::FTPArchive::Release::Suite=$suite" \
        -o "APT::FTPArchive::Release::Codename=$suite" \
        -o APT::FTPArchive::Release::Architectures=amd64 \
        -o APT::FTPArchive::Release::Components=main \
        release "dists/$suite" > "dists/$suite/Release"

    if [[ -n $gpg_key ]]; then
        command -v gpg >/dev/null || { echo 'Missing gpg for repository signing.' >&2; exit 1; }
        gpg --batch --yes --armor --detach-sign --default-key "$gpg_key" \
            -o "dists/$suite/Release.gpg" "dists/$suite/Release"
        gpg --batch --yes --clearsign --default-key "$gpg_key" \
            -o "dists/$suite/InRelease" "dists/$suite/Release"
        gpg --batch --yes --armor --export "$gpg_key" > "$out/gyos-archive-keyring.asc"
    fi
)

touch "$out/.nojekyll"
stable_ver='none'
dev_ver='none'
if [[ -f "$out/dists/trixie/main/binary-amd64/Packages" ]]; then
    stable_ver=$(awk '/^Version:/ { v=$2 } END { if (v) print v; else print "none" }' "$out/dists/trixie/main/binary-amd64/Packages")
fi
if [[ -f "$out/dists/trixie-dev/main/binary-amd64/Packages" ]]; then
    dev_ver=$(awk '/^Version:/ { v=$2 } END { if (v) print v; else print "none" }' "$out/dists/trixie-dev/main/binary-amd64/Packages")
fi

cat > "$out/index.html" <<EOF
<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>GYos APT Package Repository</title>
<style>
  body { background:#0a0a0a; color:#fafafa; font-family:ui-sans-serif,system-ui,sans-serif; max-width:720px; margin:48px auto; padding:0 20px; line-height:1.6; }
  .card { background:#111111; border:1px solid #262626; border-radius:12px; padding:20px; margin:16px 0; }
  code, pre { background:#171717; border:1px solid #27272a; border-radius:8px; padding:2px 6px; font-size:0.9em; }
  pre { padding:14px; overflow-x:auto; }
  a { color:#ededed; }
  .muted { color:#a1a1aa; }
</style>
</head>
<body>
<h1>GYos APT Repository</h1>
<p class="muted">Official Debian Trixie package repository for <code>gyos-shell</code> and <code>gyos-desktop</code>.</p>
<div class="card">
  <strong>Channels</strong>
  <ul>
    <li><code>trixie</code> (Stable): latest indexed version <code>$stable_ver</code></li>
    <li><code>trixie-dev</code> (Dev): latest indexed version <code>$dev_ver</code></li>
  </ul>
  <p><a href="gyos-archive-keyring.asc">Download ASCII GPG key</a> &middot; <a href="gyos-archive-keyring.gpg">Binary keyring</a></p>
</div>
<div class="card">
  <strong>Configure APT manually</strong>
  <pre>Types: deb
URIs: https://gy-os.github.io/gyos
Suites: trixie
Components: main
Signed-By: /usr/share/keyrings/gyos-archive-keyring.gpg</pre>
</div>
</body>
</html>
EOF

echo "APT repository ($suite @ $version) built at $out"
