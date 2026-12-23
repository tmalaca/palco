#!/usr/bin/env bash
# Every check, with no window, microphone or internet. The same one runs in CI.
#   scripts/check.sh          all of it
#   scripts/check.sh --fast   without drawing the screens (pre-commit)
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"
command -v cargo >/dev/null || { echo "Rust is missing: install it from https://rustup.rs" >&2; exit 1; }

python3 scripts/check_architecture.py
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --lib
if [[ "${1:-}" != "--fast" ]]; then
  cargo test --locked --test smoke
fi
