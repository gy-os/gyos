#!/bin/bash
set -euo pipefail
cd "$1"
export PATH="$HOME/.cargo/bin:$PATH" CARGO_TARGET_DIR="$2/cargo-target"
cargo test --locked --workspace
helper=config/desktop/usr/local/libexec/gyos-pkg-helper
sh -n "$helper"
for script in scripts/linux/*.sh; do bash -n "$script"; done
python3 -c 'import ast; ast.parse(open("scripts/linux/vm.py").read())'
sh "$helper" check-args install firefox-esr
if sh "$helper" check-args install --bad-option 2>/dev/null; then exit 1; fi

# Exercise the real dispatch without elevation, network access or package changes.
mkdir -p "$2/build"
tmp=$(mktemp -d "$2/build/helper.XXXXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
cat > "$tmp/id" <<'EOF'
#!/bin/sh
echo 0
EOF
cat > "$tmp/apt-cache" <<'EOF'
#!/bin/sh
echo '  Candidate: (none)'
EOF
cat > "$tmp/apt-get" <<'EOF'
#!/bin/sh
echo "$@"
if [ "$1" = -o ]; then exit "${UPDATE_RESULT:-0}"; fi
EOF
chmod +x "$tmp"/*
export PATH="$tmp:$PATH"
test "$(sh "$helper" install firefox-esr)" = "-o APT::Update::Error-Mode=any update
install -y --no-install-recommends -- firefox-esr"
if UPDATE_RESULT=100 sh "$helper" install firefox-esr >/dev/null; then exit 1; fi
test "$(sh "$helper" upgrade-gyos)" = 'install -y --no-install-recommends -- gyos-desktop gyos-shell'
test "$(sh "$helper" --progress upgrade-gyos | tail -1)" = '-o APT::Status-Fd=3 -o Dpkg::Use-Pty=0 install -y --no-install-recommends -- gyos-desktop gyos-shell'
if sh "$helper" --progress install --bad-option 2>/dev/null; then exit 1; fi
echo "Package helper checks passed."
