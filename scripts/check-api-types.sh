#!/usr/bin/env bash
# Drift gate for the generated TypeScript wire types: regenerate
# apps/ui/src/api-types.ts from the Rust protocol views and fail
# if the committed file differs. The wire contract has exactly one
# source of truth — the Rust structs — and this gate is what keeps
# the UI's copy from silently drifting away from it again.
set -euo pipefail
export PATH="$HOME/bin:$PATH"
cd "$(dirname "$0")/.."

FILE="apps/ui/src/api-types.ts"
before="$(sha256sum "$FILE" | cut -d' ' -f1)"
cargo test -p intendant-core-protocol --features ts --lib --locked >/dev/null 2>&1
after="$(sha256sum "$FILE" | cut -d' ' -f1)"
if [ "$before" != "$after" ]; then
  echo "check-api-types: $FILE is stale; the regenerated copy has been written in place." >&2
  echo "Review the diff, and commit the regenerated file with the change that caused it." >&2
  exit 1
fi
echo "check-api-types: generated wire types are current"
