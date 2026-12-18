#!/usr/bin/env bash
# Runs the full verification matrix for the workspace.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

# cargo fmt has no --locked option, so only the other commands pin Cargo.lock.
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --no-deps --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --locked
cargo build --release --workspace --locked
