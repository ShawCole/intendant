# Provenance Statement

This repository contains an original implementation of a unified workspace
product — identity, permissions, linking, properties, files, search, an
activity inbox, and the surfaces that stand on them — built from a
clean-room functional specification.

The specification was derived exclusively from public material (published
product pages, public documentation, public changelogs and help material)
and from observed behaviour of the reference product, Macro, exercised
through its own public interfaces on a locally run instance. No source code
of the reference product was read, copied, or consulted at any point in
producing the specification or this implementation, and no person who has
studied the reference product's source has contributed to the subsystems
they studied; where such prior study exists for any contributor, that fact
is recorded in this repository before their first contribution, per the
recorded-fact rule in CONTRIBUTING.md.

The specification set of record is the clean-room specification held in the
project owner's records (the "Clean Room" programme files: 28 subsystem
passes with discovery and observation amendments, consolidated in the
specification index and glossary, snapshot of December 2026). Every feature
in this implementation traces to that specification, to a decision recorded
in the project plan, or to a build choice recorded in
docs/limits-and-decisions-ledger.md. Equivalence is claimed only against
that December 2026 specification snapshot, not against the reference
product's continuing evolution.

The reference product's name appears in this file and in attribution
contexts only. It is not the name of this product, and no vendor name or
mark is used in the product, its packages, or its interfaces.

## Product name

This product is named **Intendant** — the king's official who ran
a whole province: its money, its records, its order, answering only to
the king. (The word is the same root as "superintendent".) The name was
settled at the project owner's direction before the first public
commit; the provisional codename used during the M1 build, and a first
chosen name set aside the same evening in favour of this one, were both
retired before any publication. The full path is recorded in
docs/limits-and-decisions-ledger.md.

## License of this implementation

This implementation is original work and is distributed under the Apache
License, Version 2.0 (see docs/LICENSE). The license file's presence from
the first commit reflects the project plan's recommendation; the final
license call rests with the project owner and gates the first *public*
release, not internal building.
