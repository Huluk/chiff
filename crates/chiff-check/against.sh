#!/bin/sh
# Compares the sounds of this checkout with those of another revision, both
# rendered here: crates/chiff-check/against.sh [REVISION], by default
# origin/main. See README.md.
set -eu

revision=$(git rev-parse --verify "${1:-origin/main}^{commit}")
cd "$(git rev-parse --show-toplevel)"
crate=crates/chiff-check
out=$PWD/target/chiff-check
base=$(mktemp -d)
trap 'git worktree remove --force "$base/chiff"; rm -rf "$base"' EXIT

git worktree add --quiet --detach "$base/chiff" "$revision"
if [ ! -d "$base/chiff/$crate" ]; then
    # Older than this crate: rendered by today's.
    cp -R "$crate" "$base/chiff/$crate"
    sed 's|^members = \[|&"crates/chiff-check", |' "$base/chiff/Cargo.toml" >"$base/Cargo.toml"
    mv "$base/Cargo.toml" "$base/chiff/Cargo.toml"
fi

(cd "$base/chiff" &&
    CARGO_TARGET_DIR="$out/build" cargo run --quiet --release -p chiff-check -- render "$out/base")
cargo run --quiet --release -p chiff-check -- render "$out/head"
cargo run --quiet --release -p chiff-check -- versions "$out/base" "$out/head"
