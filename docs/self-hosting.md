# Self-hosting Intendant

Intendant deploys as one server binary beside PostgreSQL. This
document is the operator's path: install, configure, upgrade, and
back up. It describes only what the current build does.

## Requirements

- A PostgreSQL database (developed and tested against
  PostgreSQL 16).
- The `intendant-server` binary for your platform, built from
  this repository (`cargo build --release -p intendant-server`).
- The built web UI (`apps/ui/dist`, from `npm run build` in
  `apps/ui`) on disk where the server can serve it.

## Install

1. Create a database and a role for the server:

       CREATE USER intendant WITH PASSWORD '...';
       CREATE DATABASE intendant OWNER intendant;

2. Set the environment (see Configuration below) and start the
   binary:

       DATABASE_URL=postgres://intendant:...@localhost:5432/intendant \
       UI_DIST=/opt/intendant/ui-dist \
       intendant-server

   On first start the server creates its own tables. There is
   no separate migration step: schema is created by the store
   implementation at connect time.

3. Open the server's address in a browser. The first-run flow
   creates the first account by sign-in code and the first
   Workspace.

   **Development surface, stated plainly:** in a deployment
   with no mail transport configured, the sign-in code endpoint
   returns the code to the caller so the flow can be exercised.
   A production deployment must deliver codes by mail and must
   not expose that behaviour; treat any deployment where the
   code comes back in the sign-in response as a development
   deployment.

## Configuration

Every setting is an environment variable:

| Variable       | Required | Default          | Meaning |
| -------------- | -------- | ---------------- | ------- |
| `DATABASE_URL` | yes      | —                | PostgreSQL connection string. Never printed by the server. |
| `BIND`         | no       | `127.0.0.1:8080` | Address and port to listen on. |
| `UI_DIST`      | no       | `apps/ui/dist`   | Directory of the built web UI to serve. |

Plan entitlements (storage per seat, connected mail accounts,
AI credits per seat-month) ship with the published defaults
recorded in the limits-and-decisions ledger and are assigned
per Workspace by an administrator inside the product; they are
not environment settings.

## Upgrade

1. Back up the database (below).
2. Stop the server.
3. Replace the binary (and the UI dist, if it changed).
4. Start the server. Store setup is idempotent and runs at
   connect time; there is no separate migration command in
   this build.

## Backup

The database is the whole state: a standard dump is a complete
backup.

    pg_dump "$DATABASE_URL" > intendant-backup.sql

Workspace Export (in the product, administrator-only) is a
portability artefact — a point-in-time JSON bundle with a
manifest — not a backup substitute: it excludes credentials
(provider connections export as metadata only) and is bounded
by its as-of time.

## What self-hosting does not include

- No hosted-service claims apply: there are no vendor
  certifications, no vendor mobile applications, and no
  managed backups. The Tauri desktop shell in `apps/desktop`
  compiles against a running server; mobile shells are not
  built in this milestone.
- Provider integrations (mail, calendar) run through the
  domain's provider port. This build ships a simulated provider
  used by the test suite; connecting a real provider requires
  an adapter configured for the deployment, which is operator
  work, not a setting in this document.
- The agent execution layer is a contract only in this
  milestone; agent-authored surfaces refuse plainly rather
  than simulating execution.
