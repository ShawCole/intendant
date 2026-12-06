#!/usr/bin/env bash
# Enforces the crate dependency rules from the Stack Decision Record
# (project plan, Section 10):
#   core-domain   -> core-store only
#   core-store    -> (no internal dependencies)
#   core-sync     -> core-domain, core-store
#   core-protocol -> core-domain
#   server        -> all four core crates
#   agent-host    -> core-protocol only (an agent reaches the system
#                    through the protocol, never through the domain)
# A violation fails the build.
set -euo pipefail
cd "$(dirname "$0")/.."

fail=0
check() {
  local crate_path="$1" expected="$2"
  local manifest="crates/$crate_path/Cargo.toml"
  local actual
  actual=$(grep -oE 'intendant-[a-z-]+ = \{ path' "$manifest" | sed -E 's/ = .*//' | sort -u | tr '\n' ' ' | sed 's/ $//') || true
  local exp_sorted
  exp_sorted=$(echo "$expected" | tr ' ' '\n' | sort -u | tr '\n' ' ' | sed 's/ $//')
  if [ "$actual" != "$exp_sorted" ]; then
    echo "check-deps: $crate_path internal dependencies are [$actual], allowed [$exp_sorted]" >&2
    fail=1
  fi
}

check core-domain   "intendant-core-store"
check core-store    ""
check core-sync     "intendant-core-domain intendant-core-store"
check core-protocol "intendant-core-domain"
check server        "intendant-core-domain intendant-core-store intendant-core-sync intendant-core-protocol"
check agent-host    "intendant-core-protocol"

if [ "$fail" -ne 0 ]; then
  echo "check-deps: dependency rules violated" >&2
  exit 1
fi
echo "check-deps: crate dependency rules hold"
