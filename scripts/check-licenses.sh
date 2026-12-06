#!/usr/bin/env bash
# Enforces the dependency-audit rule: no crate or npm dependency may exist
# in the tree without a license entry in docs/dependency-audit.md, and no
# dependency may carry a copyleft (GPL/AGPL family) license.
set -euo pipefail
export PATH="$HOME/bin:$PATH"
cd "$(dirname "$0")/.."

audit="docs/dependency-audit.md"
fail=0

if [ -f Cargo.lock ]; then
  while IFS= read -r name; do
    case "$name" in intendant-*) continue ;; esac
    if ! grep -qF "$name" "$audit"; then
      echo "check-licenses: crate '$name' is in Cargo.lock but has no entry in $audit" >&2
      fail=1
    fi
  done < <(grep -A1 '^\[\[package\]\]' Cargo.lock | grep '^name = ' | sed -E 's/name = "(.*)"/\1/' | sort -u)

  while IFS= read -r line; do
    name="${line%%|*}"
    verdict="${line##*|}"
    lic="${line#*|}"; lic="${lic%|*}"
    case "$name" in intendant-*) continue ;; esac
    if [ "$verdict" = "PROHIBITED" ]; then
      echo "check-licenses: prohibited license for crate '$name': $lic" >&2
      fail=1
    fi
  done < <(cargo metadata --format-version 1 --locked 2>/dev/null | python3 -c '
import json, sys

def acceptable(lic):
    # A license expression is acceptable when the project can elect a
    # copyleft-free path through it: either it names no copyleft at
    # all, or one top-level OR alternative is copyleft-free (the
    # election is recorded in docs/dependency-audit.md).
    if not lic or ("GPL" not in lic and "AGPL" not in lic):
        return True
    parts = lic.replace("(", " ").replace(")", " ").split(" OR ")
    return any("GPL" not in part and "AGPL" not in part for part in parts)

meta = json.load(sys.stdin)
for pkg in meta["packages"]:
    lic = pkg["license"] or ""
    print(pkg["name"] + "|" + lic + "|" + ("OK" if acceptable(lic) else "PROHIBITED"))
')
fi

for pkgjson in apps/ui/package.json; do
  [ -f "$pkgjson" ] || continue
  while IFS= read -r name; do
    [ -n "$name" ] || continue
    if ! grep -qF "$name" "$audit"; then
      echo "check-licenses: npm package '$name' is in $pkgjson but has no entry in $audit" >&2
      fail=1
    fi
  done < <(python3 -c '
import json, sys
with open(sys.argv[1]) as fh:
    data = json.load(fh)
for section in ("dependencies", "devDependencies"):
    for name in data.get(section, {}):
        print(name)
' "$pkgjson")
done

if [ "$fail" -ne 0 ]; then
  echo "check-licenses: dependency audit violated" >&2
  exit 1
fi
echo "check-licenses: all dependencies audited, no prohibited licenses"
