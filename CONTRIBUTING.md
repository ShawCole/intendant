# Contributing

## Developer Certificate of Origin

All contributions must be signed off under the Developer Certificate of
Origin (DCO) 1.1. Commit with `git commit -s`; the `Signed-off-by` line
certifies that you wrote the contribution or otherwise have the right to
submit it under this project's license.

## The clean-room rule (binding on every contributor)

This product is an original implementation built from a clean-room
functional specification (see docs/PROVENANCE.md). By signing off a
contribution you also affirm:

- Your contribution is **not derived from the source code of any reference
  product** (including Macro and Twenty), in whole or in part, and does not
  reproduce its internal identifiers, comments, or prose.
- You have not consulted the reference product's source code in producing
  the contribution. Behaviour is implemented from the specification, the
  project plan, or a build choice recorded in
  docs/limits-and-decisions-ledger.md — never from the original's code.
- **Recorded-fact rule:** if you have previously studied a reference
  product's source code, that fact must be recorded in docs/PROVENANCE.md
  (or disclosed to the project owner for recording) **before** your first
  contribution, and you must not contribute to the subsystems you studied.
  Silence is the only unacceptable option.

## Dependency rule

No new crate or npm dependency enters the tree without a license check
recorded in docs/dependency-audit.md in the same change. AGPL/GPL-family
and commercially-licensed reference-product code is prohibited.

## Naming rule

No vendor name or mark (of any reference product) may appear in code,
package names, identifiers, comments, or test fixtures.
