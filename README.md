# Intendant

Intendant is an original implementation of a unified workspace product,
built from a clean-room functional specification. The name is the
king's official who ran a whole province — its money, its records,
its order — answering only to the king; it is the same root as
"superintendent".

- **Provenance:** [docs/PROVENANCE.md](docs/PROVENANCE.md) — read this
  first. This implementation was built from a functional specification
  derived from public material and observed behaviour; no source code of
  any reference product was used.
- **License:** Apache License, Version 2.0 — [docs/LICENSE](docs/LICENSE)
  (provisional pending the owner's final license call, which gates the
  first public release).
- **Limits and decisions ledger:**
  [docs/limits-and-decisions-ledger.md](docs/limits-and-decisions-ledger.md)
  — every build choice, bounded value, and deliberate divergence, recorded
  as it is made.
- **Dependency audit:** [docs/dependency-audit.md](docs/dependency-audit.md)
  — every third-party dependency license-checked at introduction.

## Layout

- `crates/core-domain` — the domain model, state transitions, Actor Context
  derivation, and permission evaluation. The single authorisation path.
- `crates/core-store` — the persistence boundary (traits) plus an in-memory
  reference implementation for tests.
- `crates/core-sync` — the sync engine (streams, checkpoints, authority
  rules).
- `crates/core-protocol` — the protocol wire types and client.
- `crates/server` — the server binary: transports, the PostgreSQL
  implementation of the store boundary, workers, provider integrations.
- `crates/agent-host` — the in-product agent execution host (M4);
  contract-only placeholder in M1. Depends on core-protocol only.
- `apps/ui` — the shared React/TypeScript application.
- `apps/web` — the browser deployment of apps/ui.
- `apps/desktop`, `apps/mobile` — thin Tauri shells: embedded core plus the
  shared UI, platform bridges only, no domain logic.

## Building

    scripts/check.sh

runs formatting, lints, the full test suite, and the repository's
dependency-direction and license-audit gates.
