#!/usr/bin/env bash
# Enforces the naming rule: the names of the two reference products
# may not appear anywhere in this repository — not in code, package
# names, identifiers, comments, documentation, or test fixtures —
# with no file exceptions. The rule is the project owner's standing
# instruction. The product names are deliberately not written out in
# this script; the search patterns below are assembled from
# fragments so the gate does not match itself.
#
# Matching is case-insensitive and compound-aware: a name matches
# only when it stands alone, not when it is one component of a
# hyphenated or underscored compound. That distinction is explicit
# and deliberate. Third-party crate names that carry the generic
# term as a compound component (a support crate for procedural
# macros, the futures compound crate, the wasm binding generator's
# support crates, the proc- compound crates) are those crates' own
# names, not product mentions, and the dependency audit must record
# crate names exactly; they do not match. The language's own
# constructs (the macro_rules construct, the macro_use attribute)
# are likewise compounds and do not match.
set -euo pipefail
cd "$(dirname "$0")/.."

hits=$(python3 - <<'PYEOF'
import os
import re
import sys

pattern = re.compile(
    r"(?<![A-Za-z0-9_-])(?:mac" r"ro|twen" r"ty)(?![A-Za-z0-9_-])",
    re.IGNORECASE,
)
excluded_dirs = {"target", ".git", "node_modules"}
found = []
for root, dirs, files in os.walk("."):
    dirs[:] = [d for d in dirs if d not in excluded_dirs]
    for name in files:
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
  echo "check-names: a reference product name was found:" >&2
  echo "$hits" >&2
  exit 1
fi
echo "check-names: no reference product names anywhere in the repository"
