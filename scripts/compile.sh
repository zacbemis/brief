#!/usr/bin/env bash
set -euo pipefail

if [[ $# -lt 1 ]]; then
    echo "usage: $0 <file.brf> [-o <output>] [--emit-qbe]" >&2
    exit 1
fi

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

cargo build --quiet --manifest-path "$ROOT_DIR/Cargo.toml"
exec "$ROOT_DIR/target/debug/brief" "$@"
