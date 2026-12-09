#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

cargo clippy --manifest-path "$ROOT_DIR/Cargo.toml" --all-targets -- -D warnings
cargo build --manifest-path "$ROOT_DIR/Cargo.toml" "$@"
