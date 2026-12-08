#!/usr/bin/env bash
# Build pfae-clean release binaries into dist/.
#
#   ./build.sh                  run tests, build for this machine
#   ./build.sh <target>...      build for specific Rust targets, e.g.
#                               aarch64-apple-darwin x86_64-apple-darwin
#                               x86_64-unknown-linux-gnu x86_64-pc-windows-gnu
#   ./build.sh mac-universal    build arm64 + x86_64 and join them with lipo
#
# Set SKIP_TESTS=1 to skip `cargo test`.
# Cross targets other than macOS need a linker: install zig + cargo-zigbuild
# (used automatically when found) or build on that OS instead.
set -euo pipefail

cd "$(dirname "$0")"
NAME=pfae-clean
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
HOST=$(rustc -vV | sed -n 's/^host: //p')
DIST=dist
mkdir -p "$DIST"

log() { printf '\033[1;34m==>\033[0m %s\n' "$*"; }

ensure_target() {
    if command -v rustup >/dev/null && ! rustup target list --installed | grep -qx "$1"; then
        log "Installing Rust target $1"
        rustup target add "$1"
    fi
}

# build <target> -> prints path of the copied binary
build() {
    local target=$1 ext=""
    [[ $target == *windows* ]] && ext=".exe"
    if [[ $target == "$HOST" ]]; then
        cargo build --release --target "$target" >&2
    else
        ensure_target "$target"
        if [[ $target != *apple-darwin* ]] && command -v cargo-zigbuild >/dev/null && command -v zig >/dev/null; then
            cargo zigbuild --release --target "$target" >&2
        else
            cargo build --release --target "$target" >&2
        fi
    fi
    local out="$DIST/$NAME-$VERSION-$target$ext"
    cp "target/$target/release/$NAME$ext" "$out"
    echo "$out"
}

if [[ ${SKIP_TESTS:-0} != 1 ]]; then
    log "Running tests"
    cargo test --release --quiet
fi

targets=("$@")
[[ ${#targets[@]} -eq 0 ]] && targets=("$HOST")

for t in "${targets[@]}"; do
    if [[ $t == mac-universal ]]; then
        log "Building macOS universal binary"
        a=$(build aarch64-apple-darwin)
        b=$(build x86_64-apple-darwin)
        out="$DIST/$NAME-$VERSION-macos-universal"
        lipo -create -output "$out" "$a" "$b"
        log "Built $out"
    else
        log "Building $t"
        out=$(build "$t")
        log "Built $out"
    fi
done

ls -lh "$DIST"
