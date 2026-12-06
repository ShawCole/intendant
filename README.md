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
- **Self-hosting:** [docs/self-hosting.md](docs/self-hosting.md) —
  install, upgrade, backup, and configuration for the single-binary
  deployment.

## What exists

A workspace with members, roles, and per-item permissions; tasks and
projects; collaborative documents with append-only history; team
messaging; databases whose schema is runtime data (objects, fields,
records, views, formulas, relations — including morph relations and
junction objects); files with chunked resumable uploads; unified
search and a unified inbox with classification rules and a
per-member sensitivity scale for automatic mail classification.

Provider connections with sync streams, checkpoints, and resumable
backfill behind a provider-neutral port (the build ships a simulated
provider for tests; a deployment configures real adapters — see the
ledger for the exact boundary). Mail: threads as items in the unified
inbox, drafts, sending under the established ceilings with failures
surfaced honestly, shared inboxes with collective triage. Calendar:
provider-authoritative events, availability, free/busy, and booking
links that pause while the host calendar is disconnected. A CRM layer
(companies, contacts, opportunities, pipelines) on the database
substrate, with automatic mail association and suppression. Imports
with a mandatory plan and preview, a shared source-identity map,
resume, and undo. Plans and entitlements with one refusal shape, and
administrator workspace export — point-in-time, manifest-verified,
round-tripping through imports.

Not yet built: the agent execution layer (the agent host is a typed
contract with a plainly-refusing unavailable implementation), realtime
collaboration transport beyond the sync engine's checkpoints, and any
hosted offering. The desktop shell (Tauri) compiles; the web and
mobile directories are documented placeholders for deployments of the
shared UI.

## Layout

- `crates/core-domain` — the domain model, state transitions, Actor Context
  derivation, and permission evaluation. The single authorisation path.
- `crates/core-store` — the persistence boundary (traits) plus an in-memory
  reference implementation for tests.
- `crates/core-sync` — the sync engine over the domain event log
  (checkpoints, health).
- `crates/core-protocol` — the protocol wire types and client.
- `crates/server` — the server binary (`intendant-server`): the HTTP
  transport, the PostgreSQL implementation of the store boundary, and
  the provider-port adapters.
- `crates/agent-host` — the in-product agent execution host contract;
  execution lands in a later milestone. Depends on core-protocol only.
- `apps/ui` — the shared React/TypeScript application, served by the
  server binary.
- `apps/desktop` — the Tauri desktop shell.
- `apps/web`, `apps/mobile` — documented placeholders.

## Building

    scripts/check.sh

runs formatting, lints, the full test suite, and the repository's
dependency-direction, license-audit, and naming gates.
