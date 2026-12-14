#!/bin/bash
set -euo pipefail
key="$1/config/desktop/usr/share/keyrings/gyos-archive-keyring.gpg"
cd "$2/repo"
mkdir -p "$2/build"
work=$(mktemp -d "$2/build/verify.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
test -f dists/trixie/InRelease
for suite in dists/*; do
    echo "Checking $suite"
    verified="$work/${suite##*/}"
    sqv --keyring "$key" --output "$verified" --cleartext "$suite/InRelease"
    # Cleartext signatures omit the separator newline before the signature.
    printf '\n' >> "$verified"
    cmp "$verified" "$suite/Release"
    sqv --keyring "$key" --signature-file "$suite/Release.gpg" "$suite/Release"
    (
        cd "$suite"
        awk '/^SHA256:/{on=1; next} /^[^ ]/{on=0} on && $3 ~ /^main\// {print $1 "  " $3}' InRelease | sha256sum -c -
    )
    awk '/^Filename:/ {file=$2} /^SHA256:/ {print $2 "  " file}' "$suite/main/binary-amd64/Packages" | sha256sum -c -
done
