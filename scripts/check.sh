#!/usr/bin/env bash
# The full gate suite: formatting, lints, tests, and the repository's
# dependency-direction, license-audit, and naming gates.
set -euo pipefail
export PATH="$HOME/bin:$PATH"
cd "$(dirname "$0")/.."

cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
bash scripts/check-deps.sh
bash scripts/check-licenses.sh
bash scripts/check-names.sh
bash scripts/check-api-types.sh
echo "check: all gates green"
