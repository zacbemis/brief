#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

cargo fmt --manifest-path "$ROOT_DIR/Cargo.toml" -- --check
cargo check --manifest-path "$ROOT_DIR/Cargo.toml" --all-targets
cargo clippy --manifest-path "$ROOT_DIR/Cargo.toml" --all-targets -- -D warnings
