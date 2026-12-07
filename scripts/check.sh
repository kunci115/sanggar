#!/bin/sh
# Every gate, on the working tree. CI runs the same script.
set -eu
. "$(dirname "$0")/env.sh"
cd "$root"
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo xtask complexity
cargo test --workspace --locked
