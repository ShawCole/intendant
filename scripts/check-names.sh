#!/usr/bin/env bash
# Enforces the naming rule: no reference-product vendor name or mark may
# appear in code, package names, identifiers, comments, or test fixtures.
# Two files are permitted to name the reference product in attribution
# contexts only: docs/PROVENANCE.md and CONTRIBUTING.md.
#
# A match is the vendor word standing alone: not part of a hyphenated
# or underscored compound. A third-party crate whose name contains the
# generic term as one component of a compound crate name (a
# procedural-macro support crate, for example) is that crate's own
# name, not the vendor mark, and the dependency audit must record
# crate names exactly.
set -euo pipefail
cd "$(dirname "$0")/.."

hits=$(python3 - <<'PYEOF'
import os
import re
import sys

pattern = re.compile(r"(?<![A-Za-z0-9_-])(?:mac" r"ro|twen" r"ty)(?![A-Za-z0-9_-])")
excluded_dirs = {"target", ".git", "node_modules"}
excluded_files = {"PROVENANCE.md", "CONTRIBUTING.md"}
found = []
for root, dirs, files in os.walk("."):
    dirs[:] = [d for d in dirs if d not in excluded_dirs]
    for name in files:
        if name in excluded_files:
            continue
        path = os.path.join(root, name)
        try:
            with open(path, encoding="utf-8", errors="strict") as fh:
                for lineno, line in enumerate(fh, 1):
                    if pattern.search(line):
                        found.append(f"{path}:{lineno}:{line.rstrip()}")
        except (UnicodeDecodeError, OSError):
            continue
sys.stdout.write("\n".join(found))
PYEOF
)
if [ -n "$hits" ]; then
  echo "check-names: prohibited vendor name found:" >&2
  echo "$hits" >&2
  exit 1
fi
echo "check-names: no vendor names outside attribution contexts"
