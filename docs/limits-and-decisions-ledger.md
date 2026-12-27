# Limits and Decisions Ledger (Divergence Ledger)

This is the recreation's living record of build choices, bounded values
implemented at chosen points, deliberate divergences from the reference
product's observed behaviour, and flagged spec insufficiencies. Every entry
is the recreation's own decision — flippable by the project owner, recorded
here, never presented as a specification fact. Entries are added when the
code lands, not retrospectively.

## Seeded register — M1 build choices (from the M1 Build Brief, Section 5)

1. One-time-code validity **three minutes**, single-use (WP1) — plan
   Section 3, from the observed bracket (>153s, ≤181s).
2. Invitation expiry, session absolute lifetime, idle timeout:
   deployment-configurable with recorded defaults set at WP1 build time
   (WP1) — pass UNKNOWNs, observed lower bounds only.
3. Refresh tokens rotating and single-use (WP1) — unspecified in the pass;
   chosen.
4. Sign-in, code, and invitation rate limits exist as configurable values
   with recorded defaults (WP1) — pass requires limits; values UNKNOWN;
   observation tripped none at the tested volumes.
5. Removal authority: Admin removes Members; removing an Admin or the Owner
   is Owner-only (WP1/WP9) — **invented**; the pass's three-role amendment
   does not re-specify removal.
6. Domain-join: exact-domain match on the creator's sign-in domain, toggle
   ON by default at creation, Admin/Owner-changeable, join creates a
   Membership without an Invitation record (WP1) — toggle existence and
   default are walkthrough-established; the rest is **partly invented**.
7. Channel Sharing default level per Item Type recorded per type (Editor
   for document-class Items; Viewer where the owning pass is silent) (WP2)
   — pass leaves the default an open verification item.
8. In-flight requests honour the access decision made at request start
   (WP2/WP5) — the pass requires the build to choose.
9. Mention label rendering follows the pass (current label at read),
   diverging from the observed original (WP3) — **decided by Shaw
   2026-12-05: follow the pass.** Closed.
10. Graph ceilings as deployment configuration; Backlink and candidate page
    size **50** (WP3) — pass UNKNOWNs.
11. Pasted raw Item addresses do not auto-resolve to mentions; copied
    in-system references do (WP3) — unspecified in the pass; chosen.
12. Property Numbers stored with double semantics (WP4) — matches
    observation; diverges consciously from the pass's decimal framing.
13. Unwritten Property defaults are display defaults, not stored values
    (WP4) — the pass requires the choice be stated.
14. Empty text is unset (WP4) — the pass requires the choice be stated.
15. All four definition scopes (Database, Project, Item Type, Workspace)
    supported from day one (WP4) — the pass leaves Task scope unresolved
    and forbids cheap retrofit.
16. Typing a new Tag name while assigning creates the Tag (WP4) — pass
    leaves it open; chosen.
17. Formula expression language deferred to M2; the type and its invariants
    are M1's (WP4) — grammar unspecified in the pass.
18. File Reference implemented minimally as a File-specialised Item
    Reference (WP4/WP5) — **invented**; the type is enumerated and
    specified nowhere.
19. File size ceiling defaults to 25 mebibytes, configurable;
    upload transport is chunked and resumable (WP5) — ceiling is the
    observed instance's stated value; transport shape is the builder's
    under the pass's no-partial-File rule.
20. Trash retention defaults to thirty days, operator-configurable (WP5) —
    Trash/Restore existence established; length unstated.
21. No replace-contents action and no prior-version list in M1, though
    versions are stored (WP5) — target behaviour unestablished; scoping
    decision.
22. Quarantine release per plan decision D1: administrator release,
    audited, after re-screening (WP5) — the target's process is a terminal
    UNKNOWN.
23. Search maximum page size, Snippet bound, timeout bound, stale-token
    semantics, Recent List retention, and rate limits as recorded
    deployment values; freshness build target five seconds for M1 types
    (WP6) — pass/observation leave these open or lower-bounded.
24. Saved Search not built in M1 (WP6) — negative finding bounded, not
    established; scoping decision.
25. Classification Rules apply to future Entries only; no automatic Noise
    classification in M1 (WP7) — **decided by Shaw 2026-12-05: follow the
    observation for M1.** S05 test 23's automatic-classification expectation
    is formally amended here as M1's one declared acceptance exception,
    deferred to M3, where the automatic layer takes the form of a
    per-Member sensitivity sliding scale (off / conservative / aggressive)
    under the Member's control. Scale range, default position, and
    interaction with rule precedence are M3 scope.
26. Done-state retention operator-configurable with a recorded default;
    counts lag implemented at zero for M1 scale (WP7) — pass UNKNOWNs.
27. Go-to letter mapping and split/arrange bindings chosen by the build and
    published in the keymap (WP8) — **invented**; the pass names
    destinations, not letters, and requires publication.
28. Layout stored server-side per (Member, Workspace, device class) (WP8)
    — plan decision D9's default; diverges from the S26 pass's own
    per-device recommendation.
29. Shell numeric limits (Panes, history, cache, Layout size, go-to
    window) set as recorded values (WP8) — pass UNKNOWNs.
30. Windows desktop shell shipped (WP8) — stack-decision consequence (plan
    Section 10.1); beyond the spec's named platforms.
31. Branding basics = Workspace name, icon/initial mark, one accent colour,
    stored as Workspace policy data (WP9) — **invented** beyond the name;
    the pass specifies nothing more.
32. Re-authentication for role changes = a fresh sign-in factor within a
    recorded window (WP9) — mechanism unspecified in the pass; chosen.

## WP0 entries (2026-12-05)

33. **Provisional codename.** The repository and all crates/packages are
    named with the codename "recreation" until the project owner decides
    the product name. Flagged as a placeholder in docs/PROVENANCE.md.
34. **License file content.** docs/LICENSE carries the Apache License,
    Version 2.0 text, per the plan's recommendation; provisional until the
    owner's final license call, which gates the first public release, not
    this build.
35. **Zero external dependencies at WP0.** The Rust workspace and the UI
    package start with no third-party crates or npm packages. Every later
    dependency enters through docs/dependency-audit.md at introduction.
36. **In-memory store placement.** core-store carries the persistence
    traits plus an in-memory reference implementation used by tests and by
    pre-database development. Production drivers (PostgreSQL in the server,
    the embedded store in the shells) live outside the core, per the stack
    record; the in-memory implementation is a test/reference driver, not a
    production one. Recorded because the stack record describes core-store
    as traits-only; this is the build's reading of that line, flagged.
37. **Build venue and repository birth.** At the owner's direction
    (2026-12-05) the repository is created on the owner's GCP VM
    (the Clean Room programme's observation host) at /home/friday/recreation, so the first commit
    and the provenance statement happen there, on the owner's
    infrastructure — also M1's first deployment target. Toolchain on the
    VM: Rust 1.94.0 and Node 24.18.0 from the machine's Nix store, linked
    into ~/bin (see the audit log).
38. **Commit cadence.** At the owner's direction (2026-12-05): the first
    commit is made when M1 (WP0–WP9) is complete and its acceptance tests
    pass, containing the complete M1 with provenance statement, license,
    and this ledger. Until then the working tree on the VM is the record;
    dated snapshots of the tree are kept outside the repository at package
    boundaries as work-in-progress safety.
39. **GitHub remote.** The repository is prepared for publication under the
    owner's GitHub account (ShawCole/recreation; the name is provisional
    and renames cheaply). Git operations use the fleet's existing ShawCole
    key, copied machine-to-machine from the fleet VPS to this VM at the
    owner's direction and verified against GitHub as ShawCole on
    2026-12-05; the push happens after the first commit at M1's end. (A
    key generated on this VM for this purpose earlier the same day was
    deleted unused, at the owner's direction.)

## WP1–WP4 entries (2026-12-05, build continuation)

40. **PostgreSQL state found.** The database role and database the build
    needs were found already present on the VM with zero tables and the
    service active (their creation predates this run and its outcome had
    been flagged uncertain). The role password was not recoverable, so it
    was reset as ordinary fresh setup; the connection string lives in a
    permission-restricted file outside the repository. No schema existed
    to preserve or migrate.
41. **Persistence design.** Domain records are JSON documents behind a
    (collection, key) store boundary with atomic multi-record write
    batches; domain mutations are serialised through one write lock so
    multi-record operations are atomic at the domain level. The
    PostgreSQL implementation of the boundary lands with the server
    package in M1; the in-memory reference implementation backs the
    acceptance suites.
42. **WP1 landed — lifetimes and limits as configured defaults.** Refresh
    token life 30 days; session absolute lifetime 30 days; session idle
    timeout 7 days; invitation life 7 days; re-authentication window
    5 minutes; one-time-code attempts 5; code requests 10 per hour per
    address; invitation creates 50 per hour per member. All are
    deployment-configurable (entry 2, entry 4).
43. **WP2 landed — supported-level registry.** The set of grantable
    access levels is registered per item type (the canvas type has no
    Owner level); a grant of an unregistered level is rejected as a
    validation error, never silently downgraded. File sharing
    inheritance from a source item is exactly one hop. Space placements
    created through the link flow are bound to their structural link's
    lifetime (entry 7's defaults are realised per type at placement
    time by the caller).
44. **WP3 landed — date forms resolve in UTC.** The "tomorrow" and
    "next week" date-reference forms resolve to start-of-day UTC at
    creation and never re-resolve; a member-timezone resolution is the
    more faithful behaviour and is recorded here as a known
    simplification. Backlink ordering: link kind, source item type,
    most recent occurrence first, source label in code-point order,
    identifier.
45. **WP4 landed — built-in registry and property choices.** Seeded per
    workspace at creation: Task (Status with the five established
    options and a Not Started display default; Assignees; Due Date;
    Start Date; Companies; Contacts), Project (Status with the three
    established options and a Not Started display default; Due Date),
    Company (Stage with the four established options and no default —
    unplaced records read as unset; Owner; Revenue; Last Interaction),
    Contact (Email; Phone; Company). **No Priority definition is
    seeded**: the label set is not publicly established and the pass
    forbids inventing it. Option identifiers are slugs of their
    labels. Definition deletion requires the caller to confirm the
    exact affected-item count and cascades to values in the same
    atomic step; built-in definitions refuse deletion outright.
    Option deletion requires an explicit remap-or-clear decision
    while in use. Project- and Database-scoped definitions are stored
    with their scope but do not apply to items at this layer; their
    owning subsystems bind them. Formula definitions are creatable
    and their writes are rejected; the expression language remains
    deferred (entry 17).
46. **Cross-service locking convention.** Every public mutating
    operation takes the domain write lock; when one service must
    write through another mid-operation (property writes maintaining
    relation links), it calls the other service's lock-free internal
    variant. Read operations never take the lock.

47. **License gate refinement (2026-12-05).** The license gate now
    evaluates SPDX expressions rather than substrings: an OR
    expression passes when one alternative is copyleft-free, and the
    election is recorded in the dependency audit (one crate in the
    current tree, a platform-interface crate pulled in transitively,
    offers MIT alongside a copyleft alternative; MIT is elected and
    the copyleft alternative is not taken). A license with no
    copyleft-free path still fails the gate.

48. **Naming gate refinement (2026-12-05).** The naming gate now
    matches the vendor words standing alone, not as components of a
    hyphenated compound: a third-party crate in the tree carries the
    generic term as one component of its own hyphenated name, and the
    dependency audit is required to record crate names exactly. The
    rule keeps its force over the recreation code, identifiers,
    comments, and prose, and the gate negative demonstration still
    fires on a standalone use.

49. **WP5 files (2026-12-05).** The ingestion pipeline runs
    synchronously at ingestion: screening, type confirmation,
    preview capability, text extraction, then Ready,
    ProcessingFailed, or Quarantined. Screening matches content
    against a per-workspace signature list held in the store;
    the seeded default is the standard antivirus test string, and
    replacing the list is an administrator act, audited. Text
    extraction in this milestone covers the text family of types
    only; PDF text extraction is deferred and recorded as an
    insufficiency of the milestone, not of the specification.
    The D1 quarantine release is implemented as decided in the
    plan: administrator role plus a fresh reauthentication,
    a re-screen at release, refusal (audited) while the content
    still matches, and a pipeline re-run on release. Upload
    sessions enforce the declared size at session start against
    the 25 MiB ceiling; a completion whose staged bytes disagree
    with the declared size discards the staged data and creates
    no file. Attachment ingestion is idempotent per (source item,
    position). Downloads verify the stored SHA-256 fingerprint on
    every read.

50. **WP9 administration surface (2026-12-05).** The
    administration surface adds one rule of its own on top of the
    identity service: role changes through the administration
    surface require a fresh reauthentication grant, because the
    surface is where a hijacked administrator session would do
    the most damage; the identity service's own role change keeps
    the pass's behaviour. The surface exposes no content-read
    path at all — administration is a role, not a back door —
    and that absence is structural (no function exists) rather
    than permission-checked. Branding validation accepts CSS hex
    colours in short or long form.

51. **WP6 search (2026-12-05).** The search index in this
    milestone is the stored state itself, read fresh at query
    time: freshness lag is zero by construction, and the pass's
    bounded-lag posture is satisfied trivially at this scale.
    The operator set is the published set (type, status,
    priority, assignee, author, tag, inbox, from, to) with two
    build-documented additions: due-date and creation-date
    comparisons in ISO date form. In this milestone `from`
    evaluates as author and `to` as assignee; their mail-shaped
    meanings arrive with the mail milestone. Status and priority
    values match a choice option's full label or its slug form,
    so multi-word options stay addressable in queries. People
    values that resolve to no member fall back to plain words,
    per the pass's amendment behaviour, while unresolvable type,
    status, and tag values fail the whole query. Saved searches
    are not built in this milestone (register entry 24 stands).

52. **WP7 inbox (2026-12-05).** Entries are stored per
    (member, target) with their classification decided at
    creation; the entry record gained two fields the model
    lacked — its classification and its handled-at instant for
    Done ordering. Producers reach the feed only through the
    event pump over the domain event log, with a per-workspace
    cursor; the live mappings are direct grants (Share),
    comment-context person mentions (Mention), and the
    resolution of a mention when its occurrence is removed.
    Grant revocation is enforced at read — the entry stops
    being listable and stops counting, continuously — rather
    than by pump action, so re-granting through any path raises
    or aggregates the entry again through that grant's own
    event. Wake evaluation is lazy at read; no promoter runs in
    this milestone. Access is re-evaluated on every list and
    count, so revocation and member removal take effect
    immediately and silently, as the pass requires.

53. **Identifier serialisation (2026-12-05).** Identifiers now
    serialise as their hex string everywhere, never as a number.
    The first end-to-end run with real entropy exposed the flaw:
    a full-width 128-bit identifier exceeds the range JSON
    numbers carry, so record persistence itself failed outside
    the deterministic test entropy. The hex form was already the
    identifier's public representation on every surface; making
    it the stored form too removes the whole class. No stored
    data existed in the old form (the development database held
    no domain records), so no migration was needed.

54. **WP8 shell (2026-12-05).** Layout is stored server-side
    keyed by (member, workspace, device class), per plan
    decision D9; the classes are desktop (the Tauri shell and
    the web deployment are one class, sharing one codebase) and
    mobile. Recorded shell limits the pass leaves unknown: at
    most six panes per layout; a layout document is at most
    256 KiB serialised; a go-to sequence waits one second for
    its letter. At the pane bound the shell replaces the
    least-recently-used pane and tells the member — never a
    silent refusal, never unbounded growth. The go-to letter
    assignments are this build's invention, published in the
    shell's keymap module and in the in-app reference (g then
    ?): h Home, n Notifications, a Agents, e Email in its
    Signal view, s Sent, f Files, d Documents, t Tasks,
    c Calendar, l Channels, u Customers. Split bindings are
    likewise invented and published: Ctrl/Cmd+\ adds a pane,
    Ctrl/Cmd+Shift+W closes the focused pane, Alt+arrows move
    pane focus. The desktop shell is a Tauri project in its own
    cargo workspace (so the product workspace's dependency
    rules stand exactly as the stack record states); it
    compiles clean on this machine and carries platform
    bridges only. The Windows shell ships as a consequence of
    the stack decision, recorded as beyond-spec scope. Sign-out
    removes the member's stored layouts for every device class
    in the workspace, so the next person on a device starts
    from the first-run layout.

55. **Server, protocol, and sync landings (2026-12-05).** The
    PostgreSQL store maps the boundary directly: one records
    table keyed by (collection, key), one blobs table, and
    transact as one database transaction. The HTTP transport is
    a small standard-library server (no web framework entered
    the dependency set): JSON API plus static serving of the UI
    build, errors in the protocol's {class, message} shape.
    This deployment has no mail transport, so the sign-in code
    endpoint returns the code to the caller; that is a
    development surface, labelled as such in the UI, and a
    production deployment delivers the code by mail and never
    returns it. The protocol crate carries the wire envelope,
    the operation vocabulary, and the pass's caps as constants;
    the surfaces those caps bind land in later milestones. The
    sync engine pages the domain event log by checkpoint;
    item creation now emits its event (a creation that emitted
    nothing would have been invisible to replicas). The agent
    host is a typed contract with a plainly-refusing
    unavailable implementation, as M1 requires.

56. **Naming gate, underscore compounds (2026-12-05).** The
    naming gate's compound rule (entry 48) now covers
    underscored compounds as well as hyphenated ones: the
    desktop shell's dependency tree contains a third-party
    crate whose name ends in the generic term after an
    underscore, and the audit must record crate names exactly.
    The negative demonstration still fires on a standalone use.

57. **Query tokenisation alignment (2026-12-05).** The live
    end-to-end run exposed a tokenisation disagreement: document
    text splits into words on non-alphanumerics, but a plain
    query term was matched whole, so a hyphenated term could
    never match the hyphenated word it names. Plain query terms
    now tokenise exactly as document text does — one term per
    word — while operator values and quoted phrases keep their
    own rules. Covered by a WP6 regression test.

58. **Product name decided: Seneschal (2026-12-05).** The
    provisional codename used through the M1 build was rejected
    by the project owner, who directed that a product name be
    chosen. The name chosen is **Seneschal** — the officer who
    ran the great household: correspondence, records, accounts,
    and staff, so the owner only made decisions. The rename was
    applied mechanically across the repository, crates, and
    packages, the server binary, the shared UI, and the
    PostgreSQL role and database before any publication, so the
    public history never carries the codename. Earlier entries
    in this ledger that use the codename stand as written: they
    are the record of the build as it happened.

59. **Product name corrected: Intendant (2026-12-05).** Entry 58
    records the choice of Seneschal, made earlier the same
    evening and superseded by this entry. The project owner
    liked the household-officer direction but directed the same
    office under a different title: the final name is
    **Intendant** — the king's official who ran a whole
    province: its money, its records, its order, answering only
    to the king (the same root as "superintendent"). The rename
    was applied onward — repository, crates, packages, server
    binary, shared UI, and the PostgreSQL role and database
    — again before any publication, so the public history
    carries neither the provisional codename nor the first
    chosen name. Earlier entries that use either stand as
    written, as the record of the path taken.
60. **Reference-product names removed from all published text
    (2026-12-05).** At the project owner's direction, the names of
    the two reference products were removed from every file in
    this repository — the provenance statement, the contributor
    affirmations in CONTRIBUTING.md, and the standing rules of the
    dependency audit — and replaced with generic references ("the
    reference product", "a third-party project"). The substance
    of every affected statement is unchanged: no code from either
    reference product is or was present in the tree, and no
    attribution obligation attached to either name. The naming
    gate was strengthened in the same change: it now covers every
    file with no exceptions, and it matches case-insensitively
    (it previously exempted two files and, in effect, matched
    only lowercase occurrences, which is how one occurrence in
    the dependency audit survived it). Third-party crate names
    recorded exactly in the audit and the lockfiles are
    unaffected: a crate name carrying a generic term as one
    component of a compound (the procedural-macro support crates,
    for example) is that crate's own name, not a product
    mention, and the gate's compound-aware matching keeps that
    distinction explicit.

## Seeded register — M2 build choices (from the M2 Build Brief, Section 5)

61. Package numbering continues the M1 sequence: WP10 tasks/projects,
    WP11 documents, WP12 messaging, WP13 databases.
62. Rich-text substrate: one block-document model in core-domain shared
    by S11/S12/S13, with a plain-text projection for search, export,
    and notifications.
63. Document convergence mechanism: an operation-based sequence CRDT
    (per-operation identity, tombstoned deletions, deterministic
    interleaving) implemented in core-domain with no new dependency;
    randomised convergence tests are the proof.
64. Message edit and delete implemented per the S11 pass Section 5.1
    conditional states (edited indication; deletion marker preserving
    Thread structure and Reactions; sourced Links ended).
65. Space lifecycle: archival implemented (closed to new Messages,
    readable by Participants); no space deletion in M2.
66. Task Priority is born unset (observation amendment over the pass
    text).
67. Discussion comments are editable and deletable as established;
    deletion of the only comment removes the thread with no tombstone.
68. Rows are Items (the S15 pass over the bounded observation) — a
    deliberate divergence from the observed original.
69. Formula Columns are implemented per the S15 pass and the S06
    Formula Property with a build-designed expression language
    (same-Row references, cycle-refused, synchronous recomputation).
70. Row deletion is hard and immediate, with no restore surface
    (bounded observation), diverging deliberately from Task and
    Document soft deletion.
71. The 262,144-character statement ceiling is implemented as the
    recreation's own schema-definition and query-text length ceiling.
72. THE GRAFT (Shaw's decision, 2026-12-05): databases are built on
    the runtime-metadata schema model from the companion clean-room
    specification, composed with S15 behaviour. Generator rules G1,
    G3, G5, G6, G7, G9, G10 adopted; G2/G8 in principle, surfaces in
    M3/M4; G4 realised by Intendant's own published derivation. WP13
    will confirm this entry when the graft lands.
73. Graft composition rule: deactivation preserves (interface-hidden,
    values and links kept, store-readable); deletion destroys values
    and breaks dependents per S15. Database = Object Definition;
    Column = Field Definition; Row = Record with Item standing.
74. Removing a Select option that Records still hold is refused.
75. Field ceiling 1,600 per Object counting deleted Fields.
76. Relation On-Delete Action: four values (cascade, set null,
    restrict, no action); default set null.
77. Currency values are stored as micros with an ISO 4217 code; a
    value with only one part, or an unlisted code, is refused.
78. A Date Field supplied a date-time value stores the calendar date
    only (truncation, per the graft source's observation).
79. Morph Relations and Junction Objects are deferred to M3; WP13
    builds ordinary Relation Pairs only.
80. The position System Field is assigned in descending steps so the
    default ordering is newest first.
81. Deactivated Fields remain writable through the store/API path
    (deactivation is an interface and entry restriction, not an
    access revocation).

## WP10 entries (2026-12-05)

82. **Rich-text substrate shape (WP10 step 0).** A body is a list of
    blocks (paragraph, heading, bullet list, checklist); inlines
    carry bold/italic/code marks, a link address, a mention
    (kind + identifier; the label is display text resolved at read
    under the M1 current-label rule), and a file reference. The
    plain-text projection renders checklists as `[x]`/`[ ]` lines.
    No new dependency; the substrate is in core-domain (`richtext`).
83. **Task/Project records and the S06 mirror.** Task and Project
    truth lives in dedicated records keyed by their Item
    identifiers; Status, Priority, and Assignees are mirrored into
    the seeded S06 property values on every change so generic
    property surfaces read the same truth. The seeded registry
    gains a Priority definition for Task and Project (Low, Medium,
    High, Urgent; no default — born unset) and Assignees/Priority
    definitions for Project, which M1 had not seeded.
84. **Team sharing as grants.** The team-sharing switch is realised
    as Viewer grants to the workspace's current members at
    creation, and Assignees receive Editor grants. Standing always
    requires an active membership, so leaving the team ends access
    immediately while the assignment record remains — the S12
    Section 4.4 behaviour through the M1 grant machinery, with no
    second sharing model.
85. **Control boundary and administrator standing.** The S12
    creator + Assignees boundary is enforced on every WP10
    mutation. Workspace Admin/Owner roles also hold control and
    deletion standing (the pass gives Administrators deletion
    standing under the administration rules; control-by-role is
    the build's extension of that, recorded here).
86. **Customer-records access at the property layer.** Until the
    M3 customer surface owns the standing, an actor holds
    customer-records access when their role is Admin/Owner or an
    administrator has recorded an explicit grant. WP10 filters
    Companies/Contacts values at read for everyone else, per
    S12 rule 12, and refuses their writes.
87. **Task dates carry their timezone offset.** A TaskDate stores
    the calendar date, an optional HH:MM time, and the owning
    Member's timezone offset in minutes east of UTC, supplied in
    the creation context. A bare date's effective instant is
    09:00 at that offset (S12 amendment 2). No timezone database
    dependency is taken; offsets are values, not zone names.
88. **Agent assignees are opaque identifiers.** M1 has no agent
    registry, so an agent Assignee is an identifier with kind
    Agent; assignment starts a Task Session record and posts its
    link as a system Discussion comment. Execution is M4.
89. **Discussion deletion standing.** Comments are editable by
    their author only (edited timestamp kept, prior text never
    exposed); deletable by the author or the owning Task/Project
    creator. There is no thread record apart from its comments,
    so deleting the only comment removes the thread exactly.
90. **Code-change ladder.** Per the brief: branch created moves
    to In Progress, change opened moves to In Review, merge moves
    to Completed; never backwards; Canceled never moves. Events
    that do not move a Task are recorded in its history with
    cause class "automatic-ignored" and their cause reference,
    so the S12 test-14 audit expectation is observable. The
    residual branch-versus-opening ambiguity in the amendments is
    noted; the brief's ladder governs.
91. **Pagination token.** View pagination uses an opaque token of
    the form `off:<n>` over the final flattened ordering (the
    token's opacity is to clients; its construction is recorded
    here, as in M1's choices).
92. **Bulk-from-checklist API shape.** The WP10 API takes the
    selected checklist item texts in selection order (the
    Document-side selection and body extraction land with WP11);
    empty items are skipped and reported with their index, and
    each created Task is independent. The HTTP surface carries
    Task descriptions as their plain-text projection
    (`description_text`); full block bodies move through the
    domain API in this package.
93. **Saved Views.** S12 Saved Views are stored as their own
    records (owner, optional team sharing, target Tasks/Projects,
    view kind, grouping, sort, Status/Priority filters) on the
    M1 substrate concepts; applying one runs the named view and
    then the view's filters. Project-target views are stored and
    listed; their grouped application lands with the Projects
    surface expansion (the record and access rules are WP10's).
94. **CI toolchain gate (process entry, 2026-12-05).** The WP10
    push failed CI deterministically (exit 101 in the gate step)
    while every local gate passed. Root cause, established by
    reproducing the CI environment: CI installs the current
    stable toolchain (rustc/clippy 1.100.1) while this machine
    builds with 1.94.0, and the newer clippy rejects four sites
    in WP10 code under -D warnings (two unnecessary_sort_by,
    two needless_bool) that the older clippy accepts. Fixed by
    applying the newer lints' own suggestions; no behaviour
    change. Standing rule for the remainder of the build: every
    package gate runs BOTH toolchains (the local check.sh and
    the current stable clippy + test suite in a clean checkout
    against an empty database) before pushing.

## WP11 entries (2026-12-05)

95. **Convergence mechanism (WP11, build choice 63 realised).** An
    operation-based sequence CRDT in core-domain (`documents`
    module), no new dependency. Each edit is an Insert or Delete
    operation with per-operation identity (actor + per-actor
    counter); a redelivered operation is detected by identity and
    applies zero extra times. Characters form a tree by causal
    parent (`prev`); siblings order by operation identity
    descending and the visible sequence is a deterministic
    pre-order traversal, so the body depends only on the operation
    set, never on delivery order. Deletions are tombstones.
    Operations delivered before their causal parent buffer and
    drain when the parent lands. Inserts that belong to one typing
    burst chain on the previous operation's identity rather than a
    recomputed visible index. The Document record carries the CRDT
    state alongside the rich-text body; the body is re-derived from
    the converged text after operation edits, and the CRDT is
    seeded lazily (owner-attributed linear chain) from the body's
    plain text when the first operation edit arrives. Proof: the
    randomised convergence test in `wp11_documents.rs` (random
    operation sequences from three actors, differently shuffled
    deliveries, identical bodies) plus an explicit duplicate-
    delivery test (S13 test 20).
96. **Embedded View resolution and the WP13 remainder.** Embedded
    View blocks live on the shared substrate (target kind +
    identifier + label; the block stores no data). At read, the
    Document service resolves each block through the
    `EmbeddedTargetResolver` trait under the READER's standing:
    Live (current label as summary), Inaccessible (the reader
    cannot open the target; nothing about it is revealed), or
    Unavailable (target deleted). The domain's own implementation
    covers Saved Views and Item/task-view targets. Database and
    DatabaseView targets currently resolve to Unavailable through
    the same trait. WP13 REMAINDER, exactly: implement
    `EmbeddedTargetResolver` for Database/DatabaseView targets
    against the database registry (live rows under the reader's
    standing, re-run per read), then activate the deferred halves
    of S13 test 3 and S15 test 6 — the WP11 test
    `test3_embedded_database_view_deferred_to_wp13` pins the
    pre-WP13 contract and its resolution assertions are the part
    WP13 replaces with live-data assertions. Saved Query embedding
    (WP13 scope in the brief) rides the same trait.
97. **Presence transport.** Presence is a process-local in-memory
    registry in core-domain's documents module (not the sync
    engine's ephemeral channel — the M1 sync surface exposes no
    per-Document presence channel to build on, and the brief lists
    the transport as a build choice). Joining, listing, and leaving
    all require Viewer standing on the Document, so presence is
    visible only to Members who can open it; entries expire 30 s
    after last activity; nothing is written to the store.
98. **Comment Anchor re-evaluation.** A selection anchor stores the
    quoted text plus its range. Re-evaluation against the current
    plain text: the full quote anchors where it now appears; on
    partial deletion the anchor shrinks to the longer surviving
    end of the quote (a contiguous deletion leaves a prefix, a
    suffix, or both; prefix wins ties; fragments under two
    characters do not count for quotes longer than two, so a lone
    coincidental character is not surviving text); when neither
    end survives the anchor is Detached and the Comment survives.
    Document-level comments anchor to the Document itself
    (amendment item 4) and are returned as the discussion thread
    alongside content.
99. **Comment mentions and non-openers.** Comment mentions are
    recorded as S03 mention occurrences in Comment context and the
    inbox pump raises the Mention Entry — which, under the M1
    inbox intake rule, happens only for a member who can open the
    Document. A mentioned non-opener therefore receives no entry
    and nothing about the Document (title or content) is revealed
    to them; this is the generic-terms leg of S13 test 9 as the
    M1 intake rule shapes it, and the WP11 test asserts both legs
    (opener notified; non-opener's inbox carries no entry for the
    Document). Body mentions are Body-context occurrences: links
    and backlinks, no entries, no grants (S05 test 24's force,
    completed here).
100. **Version granularity.** A Version snapshot is taken at
     creation; subsequent edits by the same primary editor on the
     same calendar day aggregate into the head Version's snapshot
     (the head is the open aggregation window), and a new Version
     starts when the day or the primary editor changes — the
     pass's stated floor, no finer rule being specified. Restore
     always appends a new head (never aggregates) attributed to
     the restorer with `restored_from` recorded; restoring the
     Version that is already current is an idempotent no-op
     reported as such. Property changes go through S06 and never
     touch history (tested).
101. **Export reference format.** Markdown export serialises a
     mention as its display label plus ` (ref: member:<hex>)` /
     ` (ref: item:<hex>)` / ` (ref: space:<hex>)` (file references
     as ` (ref: file:<hex>)`), and an Embedded View as
     `[embedded view: <Kind>:<hex>]`. The optional labelled,
     timestamped snapshot for Embedded Views is not built (the
     brief's Section 8 records it as not built; reference only).
102. **Revocation at the sync boundary.** Offline synchronisation
     is the `sync_offline_edits` operation: with Editor standing
     it is exactly `apply_edit_ops`; without it, nothing is
     applied and the outcome is `RejectedRevoked` carrying the
     unapplied operations and the retained local text (stated
     server-side as the current body plus the unapplied
     operations' inserted characters in order; the client's own
     copy remains authoritative). Tested at this boundary (S13
     test 16).
103. **Document search corpus.** S04's per-item field builder now
     loads the Document record for Document items and indexes the
     body's plain-text projection, so an untitled Document (empty
     name on every backend surface, amendment item 6) is findable
     by its body. Permission filtering remains the search layer's
     own, before ranking and counting.

## WP12 entries (2026-12-05)

104. **Message edit and delete (build choice 64 realised).**
     Editing is author-only; the edited Message carries an
     edited indication (an edited-at timestamp) and its prior
     bodies are retained on the Message record for the author
     and audit only — no other Participant can read them, and
     no history surface exposes them. Deletion is by the author,
     or by a Workspace Admin or Owner (audited when not the
     author). A deleted Message becomes a deletion marker: its
     body is emptied, Thread structure and Reactions are
     preserved, its mention occurrences are removed so the
     Links it sourced end, and it leaves the search corpus.
     Attempting to reply to a deleted Message, react to one,
     edit one, or create a Task from one is refused.
105. **Space lifecycle (build choice 65 realised).** Archival
     is implemented: an archived space is closed to new
     Messages (a conflict result) and remains readable by its
     Participants; unarchival is offered as its inverse. No
     space deletion operation exists in the messaging surface.
106. **Priority Classification rule for Conversation Activity
     intake.** A Conversation Activity Entry is raised for a
     Participant when a Message arrives in a Direct Message,
     Group Conversation, or Agent Conversation space they
     participate in, or when a Message replies in a Thread
     they participate in (as root author, prior replier, or
     mentioned Member). Ordinary unmentioned Channel traffic
     raises no Entry, whatever the preference level. The
     Entry classification is decided by the S05 intake itself
     (the member classification rules, else the Signal
     default). Notification Preference gates intake: Mentions
     only and Muted suppress Conversation Activity Entries;
     Snoozed does not (the Entry stays visible in the Inbox);
     a direct Mention Entry is never suppressed by any level,
     including Muted.
107. **Messaging kinds on the Conversation Space substrate.**
     The substrate kind set is fixed (Team, Private, Direct)
     and immutable, so the messaging kind (Channel, Direct
     Message, Group Conversation, Agent Conversation) and the
     Channel visibility are carried on the messaging space
     record, mapped onto the substrate as: Team-visible
     Channel to Team, Private Channel and Group Conversation
     to Private, Direct Message and Agent Conversation to
     Direct. Direct Message uniqueness is enforced on the
     messaging record unordered pair per Workspace.
108. **Agent representation in spaces.** An Agent Actor holds
     no Membership; agent identifiers are registered per
     Workspace when an agent first participates or is
     mentioned into a session. Because the member-mention path
     requires a Membership target, a mention of an Agent is
     written directly as a Person Reference Link with its
     occurrence. Mentioning an Agent that is not yet a
     Participant adds it as one and opens the session Thread
     record on the Message; a second mention on the same root
     reuses the open session. Agent sends run through the same
     acceptance path with the Agent as author.
109. **Message Items and sharing derivation.** A Message is an
     Item of the newly registered Message type. At acceptance
     the Message Item is placed into its space at Viewer
     level, so S02 filtering, search, and the S05 intake
     access check all agree on who can open it. A mentioned
     Item is placed into the space at Viewer level when the
     author holds at least Editor standing on it (the S02
     placement rule); when the author holds less, the mention
     Link is still created and the placement is skipped — the
     mention renders, the sharing derivation does not widen.
     A mention of an Item the author cannot open at all
     degrades to plain text, per the S03 fallback; a mention
     of a missing or deleted Item rejects the send whole.
110. **Reaction symbol set.** The standard set is fixed in the
     domain as ten pictorial symbols; an unrecognised symbol
     is a validation error, never stored as free text. The
     toggle behaviour of the pass is implemented as specified.
111. **Rejoin Read Position.** A rejoining Participant keeps
     the Read Position held at leaving (the pass Section 5.1
     specification), so absence traffic is unread in the
     space view; no Inbox Entries arise for the absence
     period because intake iterates active Participants only.
112. **Mark-unread semantics (established operation).** With a
     target Message, the Read Position moves to just before
     it; without one, to just before the latest Message.
     Read Positions never move backwards through any other
     operation.
113. **Drafts.** The server stores no drafts (settled
     negative): there is no draft record, collection, or
     endpoint. The UI draft is component-local state, and a
     rejected send returns its reason while the client keeps
     the composition.
114. **Guest participation in spaces.** A Guest is admitted
     to exactly the space their Guest Participation record is
     bound to (scope kind "space", the space as scope
     reference); the Guest Participant is keyed by the
     participation identifier, and the guest space list and
     history read run under the participation alone.
115. **Message search corpus.** The S04 field builder loads
     the Message record for Message Items and indexes the
     body plain-text projection; a deleted Message indexes
     nothing. Permission filtering remains the search layer's
     own, before ranking and counting, so a Private Channel
     and its Messages are invisible to non-Participants in
     results and counts alike.
116. **THE GRAFT AS BUILT (WP13, confirming entry 72).** Databases
     are built on the runtime-metadata schema model of the
     companion specification, composed with S15 behaviour exactly
     as the M2 brief Section 3 WP13 frames it. Generator rules
     G1, G3, G5, G6, G7, G9, G10 are in force in
     `crates/core-domain/src/databases.rs`; G2 and G8 remain
     adopted in principle with surfaces in M3/M4; G4 is realised
     by the derivation at entry 117. The full S15 Section 11
     matrix and the graft acceptance selections pass as
     automated tests in `crates/core-domain/tests/wp13_databases.rs`.
117. **Registry design.** Object Definitions and Field
     Definitions are runtime records in dedicated store
     collections (`db_objects`, `db_fields`, `db_records`,
     `db_views`, `db_queries`). A Database's Object identifier
     IS its Item identifier, and a Row's Record identifier IS
     its Item identifier (item type "DatabaseRow", added to the
     registry), so Rows are mentionable, linkable, searchable,
     and triageable with no second identity (entry 68). G4
     derivation, published here: definition names are the API
     names — a Field's API name is its registry name, validated
     lowercase-initial letters-and-digits, never a reserved word
     (at least "type" and "workflow" are refused, per the
     companion specification's published examples); an Object's
     operation names derive from its singular and plural names
     (the build stores singular as the Database name and plural
     as the name plus "s" until a settings surface collects
     both forms distinctly — recorded as an insufficiency, not
     a silent choice). The System Fields (identifier, creation
     time, last-update time, created-by, updated-by, position,
     deletion marker) are carried on every Record and projected
     as system Field Definitions on every Object; they are never
     member-writable and never deletable.
118. **Formula expression language (entry 69 realised).**
     Hand-built, no new dependency: same-Row Field references
     by API name, number/string/boolean literals, arithmetic
     (+ - * /), comparison (= != > >= < <=), parentheses, and
     the function set LEN, CONCAT, UPPER, LOWER, ABS, MIN, MAX,
     COALESCE. Deterministic, no external calls. One engine
     (`databases::eval_formula`) serves Formula Columns and is
     the engine the S06 Formula Property surface consumes.
     Recomputation is synchronous by construction: Formula
     values are computed at read in dependency order and never
     cached, so no reader can see a stale value. Cycles are
     refused at definition (self-reference directly, and the
     whole formula graph is cycle-checked on every Formula
     creation). A Formula whose referenced Column is deleted
     renders Broken: Cells unavailable, never zero, never stale.
119. **Composition choices in force.** Deactivation preserves
     (entry 73): interface-hidden, new interface values refused,
     stored values and relation links kept, store/API writes
     still land (entry 81, via the store write path). Deletion
     of a Field destroys its values and puts dependent Views
     (broken filter clauses, reported and ignored for
     matching), Formulas (Broken), and Queries into
     broken-reference states. Relation Pairs are atomic: a
     forced failure on the second side leaves neither side.
     On-Delete defaults to set null (entry 76); with no action,
     the holding reference remains and renders broken (S15 rule
     4). Uniqueness: the setting check counts values on deleted
     Records (tombstones are retained internally for exactly
     this check and for nothing else — they are never readable
     or restorable, entry 70 stands); ordinary write
     enforcement counts live Records only, the leg the
     companion specification leaves open. Currency codes are
     validated against the embedded ISO 4217 alphabetic list;
     codes the companion observation found refused (including
     XXX and BTC) are not in the list and are refused.
120. **Deferred graft elements.** Morph Relations and Junction
     Objects (entry 79) are not built. The application-sync
     machinery is not built: definitions carry an optional
     Universal Identifier and an owning-source marker
     ("settings") from the start, so the M3+ application
     surface is not a retrofit. G2 (generated documentation)
     and G8 (event projection) surfaces land in M3/M4. The
     generated surface's 200-Field default read set is not
     reproduced: this build's read surface is the domain and
     transport of this repository, whose Row reads always
     carry the full live Field set; the default-set rule is
     recorded here as a known non-equivalence with the
     companion specification's generated API, to be revisited
     if a generated-API surface is built in M3+.
121. **WP11 activation (entry 96 remainder closed).** The
     `EmbeddedTargetResolver` now resolves Database and
     DatabaseView targets live through the registry: live rows
     per read under the reader's standing, an inaccessible
     rendering with nothing leaked for a reader without
     standing, and unavailable for a deleted target. Saved
     Query embedding rides the same trait. The WP11 pinning
     test is replaced by live-data assertions (S13 test 3 /
     S15 test 6).
122. **Schema standing in M2 terms.** Schema changes (Database
     creation, Field creation/rename/deactivation/deletion,
     uniqueness, option changes, Label Identifier designation,
     Database deletion) require the administration standing —
     in M2's role terms, Admin or Owner. Reading the schema
     follows the Object's own Item permissions; Row writes
     require Editor on the Database Item; Row reads require
     Viewer. Per-Field permission narrowing (G6) is projected
     in the registry — every Field enters at the Object
     baseline from creation — while enforcement in M2 is at
     Object granularity; per-Field enforcement is M3 work,
     recorded here rather than silently assumed.
123. **Ceilings as built.** The 262,144-character ceiling
     (entry 71) is enforced on Saved Query definition text and
     Formula definition text. Floors verified by test: 2,000
     Rows, 46 Columns in the floors test (41 required), 15
     saved Views, a 262,043-character text Cell, and the
     1,600-Field ceiling counting deleted Fields (entry 75),
     refused as a validation error. Row positions are assigned
     0, -1, -2, ... in creation order (descending steps, entry
     80), so the default order is newest first; the default
     View itself sorts by creation time per S15 Section 2.3.
124. **Composite values.** The companion specification's
     discovery amendment adopts part-merge update semantics;
     in this build's typed domain a composite Cell value
     (Currency, Links-style URL, structured JSON) is complete
     by construction — an incomplete Currency value cannot be
     expressed and an empty code is refused at create — so
     part-merge has no partial value to merge at the domain
     surface. Per-part addressing of composites is recorded
     as M3 import-surface work, where the amendment's evidence
     applies. Date Fields truncate a supplied date-time to
     its calendar date in UTC (entry 78).
125. **Conflicts found and resolved.** (a) S15's default-View
     sort (creation time) versus the graft observation's
     position order (newest first): both are kept — position
     carries the newest-first record order, the default View
     sorts by creation time as S15 specifies. (b) The graft
     pass leaves permanent option removal open; entry 74's
     refusal stands and is tested. (c) The observed original
     silently cleared values when an option was removed; not
     reproduced (entry 74). (d) S15 test 19's broken-filter
     behaviour is implemented as: the clause is moved to the
     View's broken-clause list at Field deletion, reported on
     the View record, and ignored for matching.
126. **Provider credentials are referenced, never held.** A
     Provider Connection record carries a credential reference
     into deployment secret storage; no credential value enters
     the domain, the store, or any export. The brief's
     stronger phrasing (a reference into the connected-identity
     mechanism) is realised as this deployment-level reference,
     because the M1 identity mechanism holds provider sign-in
     sessions for people, not service credentials for sync.
127. **The provider port and the simulated provider.** The
     domain defines a provider-neutral port (backfill page,
     changes after checkpoint, head checkpoint, submit, revoke);
     the server fulfils it through deployment-configured
     adapters. This build ships a faithful in-memory provider
     behind the same port — full history, ordered change log,
     idempotent submission, injectable failure modes — and the
     acceptance tests run against it. No real provider credential
     exists in the build environment and none was invented: live
     exercise is an operator acceptance step, recorded as open
     in entry 138. Outbound actions pass through a submission
     ledger keyed by idempotency key: a repeat returns the
     recorded outcome; an unresolved outcome blocks
     re-submission. Zero new dependencies were needed.
128. **Disconnect is not delete (plan decision D2).** On
     disconnect, mirrored mail and calendar content stays as
     workspace content marked source-disconnected, streams stop,
     and the credential reference is dropped. Reconnect with the
     same account resumes the streams; a different account is
     refused as an identity mismatch and the mirror is untouched.
129. **Honest send failure (deliberate divergence).** The
     reference product silently dropped sends in a size bracket
     above roughly 1.56-1.59 MB encoded (observation). This
     product refuses a send request over the exact 2,097,152-byte
     ceiling before submission and surfaces every failure —
     refused, provider-rejected, or unresolved — with the Draft
     preserved and the reason recorded on it. An unresolved
     outcome blocks re-submission of the draft. A
     provider-rejected draft retries as a NEW submission under a
     fresh idempotency key (per-attempt keys), because the ledger
     correctly returns the recorded outcome for the old key.
130. **The classification scale (Shaw's design, fixed).**
     Three positions — Off, Conservative, Aggressive — stored per
     Member per Workspace; the default is Conservative.
     Precedence is absolute: Classification Rules first (address
     over domain); the automatic layer applies only when no rule
     matches; manual reclassification always wins for its Entry;
     provider importance markings play no part. Off classifies
     nothing automatically. Conservative makes Noise of
     high-confidence bulk classes only (newsletters and bulk
     mail, receipts, promotions, automated notifications with
     bulk signals). Aggressive adds delivery and shipping
     updates, system and calendar notifications, social digests,
     and statements. Directed requests, questions, human-thread
     replies, and by-name work-bearing asks stay Signal at every
     position, and ambiguity resolves to Signal. The classifier
     is a deterministic pure function of source and content
     class; its failure defaults to Signal. Changes are
     prospective only.
131. **Shared Inboxes are collective for Triage and Seen.**
     The pass left shared-inbox Seen open; observation settled
     both as collective on the local build, and this build
     follows the observation: one handler's Done or Seen is
     every handler's, with each handling action recorded
     against the handler who acted. A removed handler's
     entries are removed and they receive no new ones; their
     handling history stays in the record.
138. **The live-provider boundary.** Every sync, mail, and
     calendar acceptance result in this milestone is at the
     provider port contract against the simulated provider. No
     real provider credential exists in the build environment,
     and the plan's exit line "a real external mailbox
     completes backfill" remains open at the live wire until an
     operator configures one. This is stated, not papered over:
     the adapter contract, the failure modes, and the honesty
     rules are all exercised; the wire is not.
139. **M1's declared acceptance exception is retired.** S05
     test 23 as amended (entry 25) stood as M1's one declared
     exception: no automatic Noise classification. The automatic
     layer now exists (entry 130); at the Conservative default,
     S05 test 23 and S10 test 23 pass as written. The exception
     is closed, not carried.
140. **Dual-toolchain gate mechanics (process).** The first M3
     push failed CI in 13 seconds: stable clippy's
     unnecessary_sort_by on two descending sorts in the new
     code — the same failure class as entry 94. The local
     "stable" run that was supposed to catch it had silently
     used the older toolchain throughout, because check.sh
     prepends /home/friday/bin to PATH. Standing procedure, amended:
     the second-toolchain gate runs the second toolchain's
     binaries directly (explicit PATH without /home/friday/bin), and
     check.sh's own PATH line is never taken as evidence of
     which toolchain ran. The two sorts were fixed with the
     lint's own suggestion (sort_by_key with Reverse); no
     behaviour changed.
134. **Booking Link expiry.** No expiry by default; the owner
     may set an expiry and may pause and resume a link. A paused
     link shows no slots and accepts no bookings; an expired link
     behaves the same. (The brief's D-defaults placed this
     here; entry 136 records the remaining retention defaults.)
142. **Zones without a time-zone database.** Events store
     absolute instants; rendering follows an explicit UTC offset
     supplied by the client, and booking windows are computed in
     UTC day parts. The pass's originating-zone DST behaviour
     is therefore honoured for instants (an event never moves)
     but full named-zone DST rule rendering awaits a time-zone
     database dependency, which this milestone does not take.
     Stated plainly rather than simulated.
132. **Duplicate-address matching rule (S16 required the
     rebuild to state it).** When several Contacts hold the same
     address, automatic matching takes the first by creation
     time, then by identifier, and the full holder list is
     always retrievable so the ambiguity is surfaced on both
     records rather than hidden.
133. **CRM record access basis.** Team Sharing: every Member
     of the Workspace can read and edit Companies, Contacts, and
     Opportunities; Guests have no standing. The pass reports
     this basis without establishing it; it is adopted because
     the milestone needs a rule and the pass names this one. A
     per-record restriction layer is not built in M3.
141. **Morph Relations and Junction Objects (the graft'
     deferral, built for the CRM attachment model).** A Morph
     Relation is a Relation Field whose value may reference
     Records of more than one Object type; validation checks the
     referenced Record's Object against the target set. A
     Junction Object is an ordinary registry Object whose two
     Relation Pairs carry a many-to-many link and which carries
     its own Fields. The CRM Associations Object is the first
     Junction Object: its record side is a Morph Relation over
     Companies and Contacts (extended to Threads, Events, Tasks,
     and Documents by target kind), and association source and
     suppression state live on the Junction Record, which is
     what makes suppression durable across re-sync.
136. **Retention defaults.** Done Inbox Entries are pruned on
     the M1 schedule; Booking Links carry no expiry unless the
     owner sets one (entry 134); Export artefacts are retained
     until the requesting administrator deletes them. No other
     retention default is introduced by M3.
137. **Import sources are adapters.** Tabular data, markdown
     files, and the three dedicated source shapes discovery
     established (a document/notes export, a task-tracker
     export, a team-chat export) are adapters producing staged
     objects over the one Plan / preview / Batch contract; no
     source has its own execution path. The team-chat adapter
     imports channel archives as documents — it does not
     pretend to recreate live channels, and no Import artefact
     claims to be a Sync. The Update-conflict rule is the
     build's stated choice where the pass leaves it open: a
     field whose current value differs from what the import
     last wrote is member-edited and is kept, and the Batch
     outcome names it.
135. **AI usage metering (decision D6).** AI usage is metered
     in credits with absolute published launch defaults: Free
     100, Pro 1,000, Business 5,000, Max 20,000 credits per
     seat-month, operator-configurable. The entitlement shape
     and the published numbers land in M3 with the plan
     catalogue; metering enforcement lands with the agent
     milestone, whose surfaces are the consumers.
143. **The Export artefact is a stored bundle.** The point-in-
     time JSON bundle is stored with the Export record and
     served through the administrator download route; file
     contents travel hex-encoded inside it. A deployment whose
     exports outgrow record storage should move artefacts to
     files behind the same record — the manifest and
     verification contract do not change.
144. **M4 build source note (process).** The M4 build brief file
     as delivered to the builder was truncated on disk partway
     through WP20 (a literal truncation marker sits where the
     remainder was cut). The build proceeds from the brief's
     surviving head, the recreation plan, and the spec passes —
     the passes are the only requirements source in any case —
     and the seeded register items that were cut are re-derived
     from the passes and recorded here as choices land.
145. **Option C scopes are implemented; the holder-access reading
     is retired.** A protocol credential carries a per-surface
     scope (None / Read / Write over the fourteen surfaces); the
     two documented classes are presets. The consent summary
     shown at issue is generated from the stored scope, so what
     was shown is what runs. Scope change is revocation plus
     reissue, never an edit.
146. **Identity methods are scope-exempt.** session.whoami and
     workspace.list carry no surface: a caller must be able to
     learn who it is before any scope question is meaningful.
     Every other method is scope-checked before the owning
     subsystem's permission evaluation runs.
147. **Mail send through the protocol.** The dispatcher refuses
     an unapproved agent-authored draft with the domain's own
     rule and message; an approved send runs through the hosting
     surface's provider port (the domain holds no provider), so
     the protocol arm reports that boundary rather than inventing
     a transport.
148. **The simulated runner boundary (M4).** Agent execution is
     built against a Runner contract in the agent-host crate;
     the shipped runner is simulated and derives a session's
     plan deterministically from the invoker's instruction by
     declared templates (one DO line per call). No live model
     wire exists in this build, no credential for one was
     invented, and session records carry the runner as
     provenance ("simulated"), never as identity.
149. **Gates are enforced in the domain, before dispatch.** The
     six S20 4.4 classes are classified in the domain from the
     planned call; a gated call becomes an Approval Request and
     the session waits. Decline ends the action and the same
     action may not be re-asked in that session. Approval
     Requests live one hour (recorded default). A session's
     plan is fixed at invocation — content read during
     execution cannot change it, and the test suite proves it
     with an adversarial document.
150. **Standing approvals and routine failure handling.** A
     standing approval covers one gate class on one Routine,
     is bounded and expiring, and is the only cover a Routine
     session can claim; expiry warnings surface one day out.
     Three consecutive failed runs disable a Routine (the
     pass's test value, stated in code). Event-triggered
     Routines consume the domain event log from a watermark,
     fire once per matching batch (catch-up-once), and never
     fire on events their own runs produced.
151. **Agent-host dependency addition.** The agent-host crate
     now depends on serde_json (already in the workspace lock
     and the dependency audit via the protocol crate) to build
     template plans; no new crate enters the tree.
152. **Maximally Permissive is a first-class preset (Shaw's
     requirement, 2026-12-05).** "So long as maximally
     permissive is a setting the user can employ, great." The
     scope model gains a named preset alongside Read Only:
     Maximally Permissive — every one of the fourteen surfaces
     at Write, chosen as a single setting for a credential or a
     persona, never assembled surface by surface. It is the
     holder-access equivalent under Option C: a credential or
     persona carrying it is refused by scope on nothing, and
     the Tool Catalogue generated for it offers every method.
     Scope::is_maximally_permissive / preset_name make the
     setting recognisable as chosen, not reconstructed.
153. **Gate behaviour under the maximal setting (resolution).**
     The six S20 4.4 gate classes are structural, not scope:
     the maximal setting does NOT remove them, and no scope
     setting silently approves a gated class. Autonomy under
     the maximal setting comes from explicit cover, as Shaw's
     requirement directs: standing approvals — previously
     Routine-scoped only (entry 150) — are now also grantable
     per Agent Actor by the invoking user (an Owner, an
     Administrator, or the issuer of a live credential the
     agent holds), covering any session that user invokes.
     Cover is personal (another user's grant does not cover my
     session), bounded, expiring, and revocable with immediate
     effect; expired or revoked cover leaves the gate holding.
     The no-re-ask-after-decline rule is unchanged: it governs
     declines, not grants, and binds at maximal scope exactly
     as elsewhere. Where the M4 brief's routine-only standing
     approval design conflicted with this requirement, the
     requirement governed.

## WP23 entries (2026-12-05)

154. **Skills are dedicated records, not CRDT Documents.** The
     amendment says Skills are Documents in the file collection
     and inherit document sharing; this build stores a Skill as
     its own record with a markdown Body and scope semantics
     equivalent to document sharing (Personal = the owner's,
     Workspace = the Workspace's), because a Skill Version in
     the pass is a whole-Body snapshot with its own retention
     rules, unlike the document engine's per-edit operations.
     The observable contract — scopes, sharing standing,
     version history, markdown storage form — is the pass's;
     the storage substrate is the build's choice.
155. **Built-in Skill names and bodies are inventions.** The
     amendment fixes the catalogue at exactly three non-editable
     Skills but the public record does not name them. The three
     built here take their subjects from the pass's own examples
     (a code-review procedure, a follow-up draft, a support
     triage) and are named code-review, follow-up-draft, and
     support-triage; their Bodies are short original procedures
     written for this build. Copy-to-edit is the way to change
     one, as the pass directs.
156. **The credential warning is a declared heuristic.** The
     pass requires the interface to warn, not refuse, when a
     Body appears to contain a credential. The build warns on a
     fixed, published pattern family (key-block markers and
     common credential labels) at save time, on create and on
     edit. It is a tripwire, not a scanner: text outside the
     family saves without a warning, and text inside it saves
     with one — never a refusal.
157. **No Body ceiling is taken.** Observation accepted Bodies
     of at least 1,000,000 characters at creation and the
     public record states no maximum, so the build imposes
     none. The library listing window the observation saw (100
     most recently updated) is a surface window, not a rule the
     domain enforces; the domain returns the full visible
     library.
158. **Specificity ranks.** Task pin, Routine attachment, and
     Session pin rank together at the top (all are pins for
     this work), above Project baseline, above Persona default,
     above Workspace availability — the pass's stated order,
     with Routine attachments placed with the pins because a
     Routine's Skills are chosen for that Routine's work. Where
     two loaded Skills sit at different levels, the session
     Transcript records which governs; that transcript note is
     the build's deterministic realisation of the pass's
     conflict reporting (the pass's surface presents the report
     to the invoker; here it is recorded where the invoker
     reads the run).
159. **Skill loads through the protocol are session-less.**
     skill.list / skill.load ride the Agents surface: discovery
     returns names and Descriptions only, a load returns the
     current Body and is recorded with its Version and no
     session. Session loads remain the primary path; the
     protocol path serves agents that hold a credential without
     a running session.
160. **Skill search is library-local in this build.** The pass
     indexes Skill names and Descriptions in the general search
     (S04); this build searches the Library directly with the
     same visibility filter, and does not register Skills as
     search Items (Skills are not Items here, entry 154). A
     Member searching the Library finds exactly what the
     general search would have shown them.
161. **Owner-leaves archiving is not automated.** The pass
     archives a departing owner's Skills and flags them for an
     administrator. Membership departure in this build does not
     yet cascade to Skill records; archive exists as an explicit
     act, and the automatic cascade is recorded here as an
     unbuilt edge, not silently dropped.

## WP24 entries (2026-12-05)

162. **The extractor set is two, declared.** Derivation reads
     structured facts only. This build declares exactly two
     extractors: task-assignment (one Assertion per Task
     assignee, from the Task record) and document-authorship
     (one per Document, from its owner). The framework is
     extractor-shaped — a new extractor is a new declared entry
     with its own derivation keys — but no extractor reads free
     text, and none was invented beyond these two for this
     milestone.
163. **Refresh is an explicit operation, not a schedule.** The
     pass's cadence is nightly and the amendment establishes
     there is no refresh-now control in the reference's
     interface. This build exposes Refresh as a domain
     operation any Member may run, recorded with counts like
     any Refresh; actuating it nightly is a deployment concern,
     the same honesty boundary as M3's provider ports. The
     builder-identity simplification rides with it: Refresh
     executes under the triggering Member's context with
     domain-internal reads, rather than under a separate system
     Agent Actor — the observable record (time, scope, counts)
     is the pass's either way.
164. **A corrected Assertion whose Sources vanish is left
     standing, not Removed.** Rule 5 removes derived
     Assertions at Refresh; rule 7 says corrections persist.
     Where both apply, this build keeps the corrected record
     (the live filter already hides it while its Sources are
     unopenable, so nothing leaks) and lets a returning Source
     re-match it. Uncorrected Assertions are Removed on
     schedule, as the pass directs.
165. **Contradiction-flagging of Member-authored Assertions is
     not implemented.** The pass permits a Refresh to flag a
     Member-authored Assertion Disputed when derivation
     contradicts it; no deterministic contradiction detector
     exists in this build, and inventing one would put words in
     Members' mouths. Member-authored Assertions are never
     revised by Refresh (the pass's hard rule); the optional
     flag is the recorded gap.
166. **The Privacy Review refuses on a declared family.** The
     observation record shows the reference's write path
     refusing when its privacy review cannot clear a write;
     this build's review is a deterministic component refusing
     three named conditions — an empty statement,
     credential-shaped material (the same declared pattern
     family as entry 156, here a refusal rather than a
     warning), and a cited Source the author cannot open.
     Every verdict, pass or refuse, is recorded and the log is
     administrators-only.
167. **Inference caution (S23 Section 9) is addressed by
     construction, partially.** Answers are composed only from
     Assertions that survived the live filter, citations name
     only Sources the asker can open, and invisible Assertions
     contribute nothing — not even to counts. What the build
     does not do is reason about what a visible Assertion might
     let an asker infer about an invisible one beyond the
     filter itself; that residual is recorded here rather than
     claimed solved.

## WP25 entries (2026-12-05)

168. **The bridge is simulated at a declared contract.** No
     live bridge exists in this build and none is claimed.
     The contract the simulation implements: the bridge
     connects outward only and authenticates with a secret
     shown once at pairing (the Workspace keeps its hash); a
     second live connection replaces the first and the
     replacement is recorded (the pass offers either behaviour
     and requires the build to state its choice); online means
     connected with a heartbeat inside 120 seconds (a build
     choice — the pass fixes no window); folder acts are
     path-checked in the Workspace, and a refused act leaves
     no record. A real bridge implements the same surface
     against a real folder.
169. **Mode B execution is a session flag, not a second
     engine.** A local-agent session is an ordinary agent
     session whose dispatch context is the holder's (delegate
     holder recorded on the session), capped by the Machine's
     permission catalogue as the invocation scope cap. The
     transcript opens with the delegation line naming mode,
     holder, machine, and agent, so the attribution chain the
     pass requires is in the session's own record.
170. **Pairing approval by a non-account is refused before it
     can count.** An approval attempt under a context whose
     user does not exist (an agent context, a routine's
     session) fails as not-found and does not consume one of
     the code's five attempts: the attempt cap guards against
     Members guessing at someone else's pairing, and a Routine
     — which may invoke external agents but may never pair a
     Machine — has no path to the approval act at all.
171. **The pairing review is rendered from the request.** What
     the approver is shown (named computer, named agents with
     custom-command warnings, named folder, the permission
     catalogue's consent summary) is a deterministic rendering
     of the recorded request plus the approved permissions,
     both of which persist — so what was shown is what stands,
     auditable after the fact.
172. **Forward events for the notification engine.** Three
     event additions land with this package, all pointers the
     S27 engine consumes: agent.session_settled at every
     terminal session transition, routine.run_finished /
     routine.run_failed at run completion, and comment ids
     (plus a document.comment_reply event) on document
     comments. Consumers read the records the events point at;
     the events carry no content of their own.

## WP26 entries (2026-12-06)

173. **The forty classes are catalogued; the producers are the
     honest subset.** The class set is the observation's forty.
     This build produces sixteen of them from real events
     (channel message, reply, reaction, mention, and invite;
     document comment, comment reply, and both document
     mention classes; new email; access granted; agent session
     waiting and settled; routine run finished and failed;
     memory dispute; computer setup; skill updated). The rest
     are catalogued and never fire — including task
     assignment, which the observation itself watched fail to
     fire from the property surface. Producing a class without
     its event would be inventing behaviour; the catalogue is
     complete so preferences and settings are stable when
     producers land.
174. **Observation governs over pass text, three times.** The
     pass's coalescing step is not implemented: bursts produce
     one record per event per channel. The pass's quiet-hours
     machinery is not implemented: the per-Item controls
     (mute, mentions-only, snooze) stand in its place. The
     digest is a single toggle with no member-selectable
     period, and it defaults off — instant delivery is the
     observed default behaviour, the digest an opt-in.
175. **Delivery is an explicit pass, and channel outcomes are
     provider-feedback records.** No background scheduler and
     no live email or push provider exist in this build.
     Queued records move when the delivery pass runs; push and
     email outcomes are decided from the feedback operations
     (token-invalid, bounce), which are the channels' contract
     surface here — the same honesty boundary as the sync
     provider ports and the simulated runner. A deployment
     wires real providers behind the same records.
176. **Device death at three consecutive failures.** The pass
     fixes the registration states (Active, Failing, Dead) and
     that a dead registration is never retried forever, but no
     count; this build moves a registration to Dead at three
     consecutive failed deliveries, visible in the Member's
     settings throughout.
177. **Email suspension at two bounces.** The pass: repeated
     bounces suspend email for the Member, with a settings
     notice. This build suspends at the second recorded
     bounce; the suspension and the bounce count live on the
     preferences record the settings surface renders.
178. **The mail Noise discipline reads the member's own Inbox
     Entry.** A thread's classification for notification
     purposes is the classification the member's Inbox Entry
     carries — rules and the sensitivity scale already decided
     it there, and the notification engine does not
     re-derive it. Noise mail creates no in-app or push
     record and, digest permitting, one held email record.
179. **M4 closes here.** The agentic layer stands: protocol
     credentials with per-surface scopes and the Maximally
     Permissive setting (entries 144-153, 168-172), agent
     actors, personas, sessions and structural gates, routines,
     skills (154-161), team memory (162-167), external agents
     in three modes (168-172), and notifications (173-178).
     Every M4 acceptance surface is exercised by automated
     tests against the domain, gated on both toolchains, with
     CI green per package. The remaining distance to a public
     release is not in this layer: it is the release act, the
     final licence call (entry 34), formal trademark
     clearance, a production sign-in delivery replacing the
     development code endpoint, and real provider adapters
     where a deployment claims live mail, calendar, push, or
     model execution — each recorded where it belongs, none of
     them silently assumed.
180. **Realtime transport is an authenticated long-poll over the
     existing HTTP surface.** The sync engine's event stream is
     exposed as a poll with a server-held wait (capped at 25
     seconds) against the caller's event checkpoint: no new
     transport dependency, no socket layer, and the same session
     authentication as every other call. A client that falls
     behind receives what it missed in order; a deployment that
     needs push transport can stand it behind the same
     subscription contract.
181. **Presence lives in the sync layer as a shared, ephemeral
     registry.** WP11's Document presence was a process-local
     registry because no channel existed; that insufficiency is
     retired. One registry now serves every surface: a presence
     record names its context Item, the Member, the surface, and
     a surface-specific detail payload, and expires thirty
     seconds after its last heartbeat. Presence is never
     persisted and never appears in the event stream; rosters
     are access-filtered, so a Member sees presence only on
     Items they can open.
182. **The subscription cursor is the sync checkpoint.** Live
     delivery and catch-up are the same read at different
     positions: a subscription opened at a checkpoint delivers
     exactly the events after it, in order, with no gaps and no
     duplicates, and reports its health (current, or diverged
     when the checkpoint is ahead of the stream). Resume after
     a disconnect is a re-open at the last delivered position.
183. **Canvas numbers, as built.** The plane is bounded at
     ±1,000,000 units on each axis and refusals name the bound;
     a read page is 300 entries with a truncation flag and the
     full count; an edit batch carries at most 100 new items,
     whole-or-nothing, against a stated scene revision — a
     stale base is a conflict that names both revisions, and a
     retried batch applies once by per-operation identity.
184. **Canvas objects follow the observation amendment; the
     unobserved features are closed.** Native objects are
     shapes, text, and connectors (a connector follows its
     endpoints by reference and dies with either); grouping is
     a scene-level field, not a container object. Canvas
     history, comments, export, and presentation/follow modes
     are NOT built: the evidence does not establish them, and
     S14's closing rule — a capability with no evidence and no
     test does not ship — closes them for this programme rather
     than leaving them silently absent.
185. **Call media sits behind a declared port with a simulated
     counterpart.** No live media wire exists in this
     environment. Signalling, lifecycle, sharing, records, and
     artifacts are real product behaviour; transport and
     transcription sit behind the media port, whose in-tree
     counterpart is simulated and whose every output carries
     the provenance string "simulated". Nothing in the tree
     claims a live call that is not one.
186. **A missed scheduled Call is a first-class record.** The
     plan's wording governs where the pass leaves the question
     open: when a scheduled Call's start passes with no
     participant joined inside the join window (fifteen
     minutes, the build's stated value), a sweep records the
     Call as missed and raises the outcome in the organiser's
     Inbox.
187. **D3 retention, as built.** Call recordings and transcripts
     follow a per-Workspace retention policy whose default is
     retain-until-deleted; a finite window purges the artifact
     content and records the purge on the Call record, which
     itself is retained.
188. **"Enters review" is the first of two events.** For the
     code-change automation: a request's first review
     submission, or its conversion from Draft to ready,
     whichever comes first. The normative Status mapping is
     evaluated over a Task's linked references as a set.
189. **The code-review visibility line.** A reference's title,
     state, and review decision are visible wherever the
     reference is linked; bodies — diffs and comment text —
     require host read access through the connection, granted
     by an administrator or the connector. Out-of-scope
     addresses degrade to plain external references: the
     address is stored, nothing is mirrored, nothing errors.
190. **D5 ceilings, as built.** At most 10,000 mirrored
     requests per Code Host Connection and 1,000 mirrored
     comments per request, as defaults an administrator can
     set per connection; hitting a ceiling refuses the new
     mirror and never truncates an existing one silently.
191. **D4, as built.** The code-change Status automation has a
     per-Workspace switch, default on, set by an administrator.
     With it off, host events still mirror and notify; no Task
     moves.
192. **S18's open questions, resolved as build rules.** Ending
     a Call for everyone belongs to the starter and to space
     participants with edit standing; a generated Summary is
     editable, with the generated original retained alongside;
     Meeting Links are reusable until revoked. Each is stated
     here because the pass leaves it open and the build had to
     choose.
193. **WP27 lands.** The sync engine is live: subscriptions,
     the shared presence registry (WP11's Document presence now
     delegates to it, its suite unmodified in expectation), the
     server poll and presence endpoints, and shell wiring
     points in the client API. Heartbeats for an Item the
     Member cannot open are refused indistinguishably from a
     missing Item, as are rosters.
194. **WP28 lands.** Canvas placements are references with S03
     backing links, so a placed Item's label is always its
     current label and a deleted Item leaves no card on any
     board; a viewer who cannot open a placed Item sees its
     position and stacking only — no label, no type, no
     reference. The item-deleted hook takes no actor context
     (deletion has no actor by the time it runs); it addresses
     link cleanup through the deleted Item's owner context,
     recorded here because it is the one place a synthetic
     context exists.
195. **WP29 lands.** "CallRecord" is registered as an Item type
     (the Call's durable record; the Call itself is a session).
     The calls module sits in the BlobStore-bounded impl block
     pattern of the files module, because recordings are Files.
     At integration the participant-list operation was named
     `call_participants`: the unqualified name already belonged
     to the messaging module, and the collision is recorded
     here rather than silently renamed. The simulated media
     state is process-wide and keyed by call id, as a real
     media service's state would be; the acceptance rig draws
     a unique entropy seed per test so call ids never collide
     inside one test process.
196. **WP30 lands, with two recorded compositions.** First, the
     Status automation's producer: WP10's three-cause ladder
     (branch created, change opened, merged) stands for the
     events it was built to record; WP30's host-event producer
     implements S19's normative set evaluation through a
     dedicated machinery entry (`apply_automation_status`) with
     the same guards — never backwards, never a Canceled Task —
     plus the manual-override rule judged against the host
     event's time. Both write the same history with their cause
     classes, so a Task's record shows which producer moved it.
     Second, an insufficiency stated plainly: review-activity
     Inbox entries are Item-keyed, so they target a linked Task;
     a reference with no linked Task raises no entry for its
     participants until a link exists. The mirror and the
     notification-worthy event are both recorded on the
     reference itself, so nothing is lost — but the Inbox
     surface for unlinked references is future work, not a
     silent gap.
197. **WP31 lands: deep links.** One stable format —
     `intendant://w/<workspace>/i/<item>` for an Item and
     `intendant://w/<workspace>/p/<surface>` for a surface —
     documented in the shell module and resolved by the domain,
     so every shell resolves identically. Inaccessible and
     nonexistent are the same answer; a link into another of
     the Member's Workspaces is a switch instruction; a
     malformed link lands the Member on the Inbox with a plain
     notice and an audit entry, never an error wall.
198. **WP31 lands: restore is a re-check.** A stored layout's
     panes are filtered against the Member's current access on
     every restore — a pane whose Item is gone, deleted, or no
     longer openable drops out, and an empty result falls back
     to the first-run Inbox layout. The stored layout is not
     rewritten by the re-check; the WP27 channel carries
     sharing changes live to shells already running. The
     mobile device class is a reduction of the same layout:
     exactly one pane, the focused survivor.
199. **The shell's offline contract.** The shell never queues
     mutations client-side: a write is a call, a failed call is
     a visible failure, and nothing is applied later in
     silence. The live channel's health is presented honestly
     (live / reconnecting / offline, after thirty seconds
     without a success), and reconnection resumes the poll at
     the last checkpoint, replaying exactly what was missed.
     Queued-but-unapplied therefore does not exist as a state;
     the pass's requirement — that it be reported, never
     silently dropped — is met by construction and stated here
     so the reasoning is on record.
200. **The mobile shell.** The mobile Tauri crate now exists
     beside the desktop one (same thin-shell pattern: platform
     bridges only, no domain logic) and compiles. The mobile
     *surface* — device class, single-pane reduction,
     restore — was already the shared UI's contract and is
     tested at the domain level; the crate is packaging.
201. **WP32 lands: Workspace deletion.** The S28 ceremony is
     built: Owner-only, the confirmation is the Workspace's
     exact name, immediate or after a seven-day cooling-off
     (cancellable until it runs; a second request while one is
     scheduled conflicts). Execution is a real deletion under
     rule 9 — content and derivatives across every collection,
     anchored through parents so database rows, task history,
     and skill attachments go with their roots, file blobs
     removed with their records. The receipt states the counts
     and what was retained: the audit trail, the plan
     assignment (the billing record), account-level records,
     and the receipt itself, which outlives the Workspace by
     design.
202. **WP32 lands: Export artefacts ride the file framework.**
     A completed Export's bundle is also an S07 File — Item,
     record, and blob through the ordinary substrate — and the
     download path reads through it. The manifest contract is
     untouched; the record's retained bundle string remains
     for verification. Deleting an Export now deletes the
     artefact File with it, so the bundle never outlives its
     Export in a side surface.
203. **WP32 lands: the skills departure cascade (closing
     161).** Membership removal — by an administrator or by
     the Member themselves, through the one removal act —
     archives the departing Member's active Skills and flags
     them (`owner_departed`) for an administrator's review;
     the review list is an administrator surface. The rest of
     the person's created content is untouched, as the removal
     rule has always stated.
204. **Closed: per-Field permission enforcement.** S15
     Section 9 states the standing rule plainly: a reader's
     standing "is Database-wide". Neither pass describes a
     per-Field grant, and M2's Object-granularity enforcement
     is therefore not a deferral but the specified behaviour;
     the G6 reference in the M2 record is the schema
     projection rule, which is built. Building a per-Field
     permission system would invent one neither pass
     describes. Closed, with the citation on record.
205. **Closed: Saved Search.** S04's own observation item 4
     resolves the existence question negatively — no
     save-a-query action exists on the observed surfaces, and
     the protocol catalogue offers saved database queries and
     views but no saved search. The pass's conditional ("if
     offered") therefore does not trigger. The M5 brief's
     survey listed it as a build candidate from the pass text
     alone; the observation record governs, and the
     correction is recorded here rather than silently
     substituted.
206. **Closed as equivalent: skills in the general search
     corpus (entry 160 stands).** The pass's requirement is
     that a Member finds Skills under the same visibility
     filter the general search would apply; the Library search
     applies exactly that filter over exactly that set. The
     general corpus is Item-keyed and Skills are not Items
     (entry 154), so a corpus registration would be a second
     index of the same set with the same answers. The
     equivalence is the build's position, recorded at 160 and
     confirmed here at the survey's close.
207. **Closed: protocol surfaces for the M5 surfaces.** The
     Option C scope model has fourteen surfaces (entries
     144-153), decided at M4; Canvas, Calls, and code-review
     records are Items and are reachable through the Items and
     Search surfaces' machinery where those surfaces apply.
     Adding protocol surfaces is a scope-model design act for
     a future milestone, not a long-tail item; the absence is
     recorded here so it is a decision, not an oversight.
208. **M5 closes here; the recreation is complete.** Realtime
     (WP27), Canvas (WP28), Calls (WP29), code-review links
     (WP30), the shell contracts (WP31), and the long tail
     (WP32) stand, each with automated acceptance tests, the
     full gate suite green on both toolchains, and CI green
     per push. The coverage survey in the M5 brief accounts
     for every spec pass and every recorded M1-M4 deferral:
     built, built-verified, or closed with its reason in
     entries 180-207. What remains before a public release is
     not engineering in this tree: the release act itself,
     the final licence call (entry 34), formal trademark
     clearance, a production sign-in delivery replacing the
     development code endpoint, real adapters behind the
     declared ports where a deployment claims live mail,
     calendar, push, model execution, call media, or a code
     host, the hierarchy design review (the four pieces
     recorded in the recreation plan as the Partner's own
     design work), and the hosted-tier and spec-publication
     calls. None of them is silently assumed anywhere in the
     tree.
209. **Enter submits single-input creation forms (live
     feedback, 2026-12-06).** Shaw's first hands-on session
     with the stand-up: pressing Enter in the workspace-name
     field did nothing; the create button had to be clicked.
     The shell now treats Enter in a single-input creation
     field as the field's create action, invoking the same
     handler the button invokes, so each handler's own
     guards (empty input refused inside the handler) govern
     both paths identically. Covered: workspace creation,
     database creation, add-row, task creation, channel
     creation, and the mail and calendar connect-account
     fields (the channel and connect handlers were extracted
     from their buttons so both paths call one function).
     Already conforming and unchanged: search (Enter runs
     the search) and the message composer (Enter sends).
     Deliberately unchanged: multi-field forms (CRM company
     and contact, guest booking), the document comment
     composer, the document editor, the mail composer, the
     command palette filter, and the import staging form —
     Enter keeps its existing meaning there, or none.
     The UI has no key-handling test harness; verification
     is by typecheck, production build, and driving the
     rebuilt UI over HTTP against the redeployed stand-up.
210. **Stage 1 token layer (component build card 0a).** The
     UI's visual values now live in one token layer
     (apps/ui/src/tokens.css): 57 custom properties — 27
     colour properties declared identically by name under
     each theme (surfaces base/raised/rail/overlay, text
     primary/secondary/tertiary, borders default/strong,
     accent primary and on-accent, hover and selected
     washes, focus ring, scrim, four status colours, five
     stage hues) and 30 theme-independent properties (six
     type sizes, four weights, twelve spacing steps on a
     4px scale, four radii, three shadows, two font stacks,
     two motion durations). Values were sampled from the
     reference capture libraries with a colour picker over
     the crops, both themes: light surfaces #fcfcfc /
     #f9f9f9 / #f5f5f5 (rail) / #ffffff, text #232323 /
     #666666, borders #ebebeb / #d9d9d9; dark surfaces
     #171717 / #191919 / #0e0e0e (rail) / #262626, text
     #ebebeb / #b3b3b3, borders #2e2e2e / #3f3f3f; the
     accent is #3e63dd in both themes (the shipped
     product's own accent, confirmed against the primary
     button captures). Marked PROVISIONAL in the token
     file header, because the captures do not evidence
     them directly: text-tertiary (#9d9d9d / #707070),
     success and warning status colours, stage hues 2, 4
     and 5 (stage 1 red and stage 3 = accent blue are
     sampled), and the type scale as a scale. Tokens are
     scoped to any [data-theme] subtree, so the app root,
     harness panels and overlay portals resolve the same
     values; the pre-Stage-1 stylesheet variables alias
     the tokens so older surfaces inherit the system
     unchanged in behaviour.
211. **Stage 1 button language is the accent form
     (branding decision).** The primary button's evidenced
     forms conflict across the reference libraries: a black
     pill in one library's light theme only, and the blue
     accent button in the other library in both themes.
     Stage 1 standardises on the blue-accent, radius/md
     form: it is the shipped product's existing accent, it
     is legible in both themes, and the black pill has no
     dark-theme evidence. The black-pill form is not
     built. Recorded here because a future design pass
     with fuller evidence may revisit it.
212. **Stage 1 visual harness and fidelity grades (build
     card 0b).** A development harness ships in the UI at
     /?harness, rendering every Stage 1 component in both
     themes with its evidenced states, from the component
     library in apps/ui/src/components.tsx. Grading
     followed the build cards' rule: Playwright/Chromium
     screenshots of the harness, compared against each
     card's named reference crops, one A–F grade per
     component per theme. Final grades — card 1 app shell
     B/B, 2 pane sidebar B/B, 3 breadcrumb trail B/B,
     4 top bar B/B, 5 settings sidebar B/B, 6 record tab
     bar B/B, 7 create menu modal B/B, 8 workspace
     switcher B/B (open menu provisional, per the card's
     own flag), 9 primary button A/A, 10 secondary button
     B/B, 11 create affordance B/B, 12 kebab button B/B,
     13 avatar B/B, 14 stage/status pill B/B, 15 record
     chip B/B, 16 illustrated empty state B/B, 17 inline
     empty text A/B. No component grades below B in
     either theme. Fixed during grading, before the final
     screenshots: the icon rail gained its own sampled
     surface tone, its unread marker took the reference's
     green (the count badge stays red), and its active
     treatment dropped an accent bar the reference does
     not have; the breadcrumb trail learned single-line
     truncation (segments shrink and ellipsize instead of
     wrapping or overflowing); the settings sidebar rows
     gained the icons the reference rows carry; the avatar
     gained its photo form in the harness; overlays
     rendered outside the app root initially resolved no
     token values (the token scoping in entry 210 is the
     fix); the kebab menu's anchor moved from the
     trigger's right edge to its left, after the
     right-anchored form opened off-canvas; the empty
     state's line illustration was redrawn after the first
     drawing failed to read at screenshot size (the art
     remains original work, per the card).
213. **Stage 1 shell-integration divergences.** Four, all
     recorded rather than silently shipped. (a) The create
     menu modal, wired into the shell, routes a picked
     type to that type's surface instead of creating the
     item in place; in-place creation from the menu is
     the surfaces' own later-stage work. The menu's
     evidenced interaction distinction is preserved:
     a mouse pick acts immediately, a keyboard selection
     is confirmed with Enter. (b) The bare "C" create
     shortcut named on the card is not bound: the
     published keymap owns key bindings and assigns g+c
     to the calendar; binding a bare C would collide with
     typing in inputs the keymap does not guard. (c) The
     workspace switcher's open menu is built to the
     card's written behaviour and marked provisional —
     no capture evidences it — and the shell persists the
     created workspace's name in local storage because
     the API exposes workspace creation but no workspace
     list to read the name back from. (d) The settings
     sidebar and the record tab bar ship in the component
     library and the harness; the surfaces that host them
     are rebuilt in their own stages, so the live shell
     does not mount them yet. The icon set is original
     stroke work throughout; the reference icon rail
     reads filled rather than stroked, which is the
     standing difference behind the shell's B grade.
214. **Stage 1.1: the pane beside the rail is contextual
     (Shaw's directive, 2026-12-08).** Stage 1 shipped the
     sidebar carrying a flat surface-navigation list next
     to the icon rail — the two menus mirrored one another.
     Shaw rejected that: the rail is the surface menu, and
     the pane beside it must be a product of the selected
     surface. The pane now renders, per surface: Inbox —
     the triage views (Default/Signal/Noise/Snoozed/Done)
     with the shell's own live counts; Messages — Channels
     (channels and group conversations), Direct messages,
     and Agents when agent conversations exist, with
     unread badges; Mail — connected accounts and the
     Threads/Drafts folders with counts; Files — the flat
     file list (the file model has no folder hierarchy in
     this build, so no tree is invented); Tasks — Views
     (All tasks/List/Board/Timeline) and Projects;
     Documents — the document list; Calendar — connected
     calendars; Databases — the database list; CRM —
     Companies/Contacts/Enrichment queue with counts;
     Export — past exports (and no create affordance: an
     export is made from the surface, not the pane).
     Search and Imports have no secondary structure — one
     search box, one staging workflow — so the pane
     collapses to nothing rather than repeat the
     navigation. Settings is not a rail surface in this
     build, so card 5's sidebar stays staged (entry 213d
     stands). Every list is read through the API under the
     member's own context, so permission filtering happens
     server-side before anything is counted or grouped.
     Three supporting changes: (a) a database list
     endpoint (GET /api/databases) with a domain listing
     that filters by read standing before display — no
     enumeration path existed, because databases are
     registry definitions the search corpus does not
     index; (b) rail icons carry a custom tooltip (the
     surface's name, shown on hover and keyboard focus,
     native title removed so the two never double up),
     and the rail column is stacking-lifted so tooltips
     paint over the pane; (c) the shell composes the pane
     sidebar's head row and groups directly, as Stage 1
     composed primitives, rather than nesting the library
     component's outer wrapper inside the shell's aside.
     Selecting a pane row steers the surface in the
     content region: a space, document, database, or file
     opens; a task view or project filters the task
     surface; a CRM row scrolls to its section.
215. **Stage 1.1: swap-by-default navigation (Shaw's
     directive, 2026-12-08).** An ordinary open — a rail
     pick, a pane row, a link between items — now replaces
     the focused pane's content; the pane count never
     grows from an ordinary click. This is a deliberate
     divergence from the reference shell model's
     pane-accumulating default, recorded as Shaw's product
     decision: he hit the pane-limit notice during his
     first exploration of the stand-up and ruled the
     accumulation out ("not six panes on the page at the
     same time"). The pane machinery survives only as an
     explicit, deliberate secondary action, in three forms:
     modifier-click (Ctrl/Cmd) on a rail item or pane row,
     a right-click context menu offering "Open in new
     pane", and the existing Mod+\ split shortcut. The
     pane-limit notice can now occur only on that
     deliberate path. Pre-existing multi-pane layouts load
     unchanged — an ordinary open swaps the focused pane
     rather than silently destroying an arrangement the
     member built deliberately. Card 1's behaviour text
     was updated to match (swap-by-default; panes opt-in
     only).
216. **Stage 1.1: cards 1–2 re-graded.** Card 0b workflow,
     harness screenshots against the cards' named crops
     (icon rail and pane sidebar, both themes), plus
     hover shots proving the rail tooltip. Card 1: B
     light, B dark — unchanged basis: the layout, tones,
     and the new contextual pane match the reference's
     model (the pane-sidebar crops evidence exactly this
     shape: surface title, create affordance, the
     surface's own grouped lists), and the standing
     difference remains the original stroke icon set
     against the reference's filled one. Card 2: B light,
     B dark — the component itself is unchanged from
     Stage 1; what changed is its content model, which
     now matches the reference instead of the flat
     navigation list Stage 1 borrowed. The tooltip is
     graded as part of card 1: visible on hover and focus
     in both themes, naming the surface, floating over
     the pane. One grading fix landed during the pass:
     the rail column's stacking lift in entry 214(b).
     Nothing below B in either theme; no divergence
     beyond entries 214–215 needs recording.
217. **Stage 2 component library: the CRM core loop
     (build cards 18–38).** Twenty-one components built into
     apps/ui/src/components.tsx on the Stage 1 primitives and
     token layer, with a Stage 2 section in the visual
     harness (apps/ui/src/harness2.tsx) rendering every
     card's states in both themes. The section is
     metadata-driven throughout: tables, boards, record
     pages, relation sections, sidebars and creation forms
     are generated from Field Definitions, never hand-built
     per object type. The field-type catalogue carried is
     the registry's full list — 21 types (9 basic, 5
     composite, 7 special) plus the 4 developer-catalogue
     types; the older "17 types" figure does not reproduce
     from the catalogue and is not used anywhere in the
     section. Wiring: the Databases surface renders its
     tables through cards 18–20; the Tasks board form is
     card 21 (drag writes the task's status through the
     existing endpoint); the CRM surface is generated from
     the Companies, Contacts and Opportunities objects'
     own field definitions (cards 36–38, 23–29, 35).
218. **Stage 2 fidelity grades (card 0b workflow).**
     Harness screenshots against each card's named crops,
     both themes, populated and empty states. Card 18 B/B;
     19 B/B; 20 B/B (bar) with menus provisional (entry
     220); 21 B/B (drag per entry 219); 22 B/B; 23 B/B;
     24 B/B; 25 B/B expanded, collapsed provisional; 26
     B/B for evidenced types, the five spec-only renderings
     (Rating, Full Name, Morph Relation, Structured JSON,
     Array) provisional against the registry's value
     domains; 27 B/B; 28 B light, dark provisional
     (unevidenced in the reference); 29 B/B (favourite
     filled state and disabled-at-ends state token-defined,
     per the card); 30 B/B; 31 B/B; 32 B/B; 33 B/B
     (settings-row open list unevidenced, provisional);
     34 B/B for the empty editor and the rendered body,
     populated editor provisional; 35 B light, dark
     provisional; 36 B/B; 37 B/B; 38 B/B. Nothing below B
     in either theme. Grading fixes landed during the
     pass: field-type icons in table headers, the outlined
     pill form for link/domain/email/phone chips, column
     separators and no-wrap cells, the "+ Add New" table
     row, row numbers on the pipeline table, the board no
     longer repeating its group field inside its cards,
     and record titles resolving through relation values.
219. **Kanban drag-to-change-status is a build decision
     (gap #24).** Whether the reference board performs the
     stage change by drag is unconfirmed in either library.
     This product ships drag as the invocation: dropping a
     card writes the grouped field's value through the
     surface's own write path (task status, company stage).
     The same change remains available without drag by
     opening the record and editing the field. Recorded
     here so the behaviour is never cited as evidenced.
220. **View-bar menus are spec-built and provisional
     (card 20's GAP).** The Filter, Sort and Options menus
     were never opened in either reference library. They
     are built from the behaviour contracts: filter
     operators from the registry's per-type operator table,
     sort as a single-field toggle, Options as field
     visibility for the current view. They are graded
     against the spec text and marked provisional in the
     code; a future capture that opens them supersedes
     this entry.
221. **Stage 2 wiring divergences and limits.** (a) The
     CRM objects are registry databases: the CRM surface
     reads their field definitions and rows through the
     database views, so the live tables are the same
     generated components the harness grades. (b) The
     board endpoint returns stage structure with no
     records on this build, and no row-update endpoint
     exists; the live board therefore groups Companies by
     their own stage field, with drag writing through the
     company-stage endpoint, while Opportunities — which
     have no write path for stage — appear in the pipeline
     table (card 38). (c) Pipelines have no list endpoint;
     the client keeps a local registry of the pipelines it
     created (localStorage) for the sidebar and the
     pipeline filter. (d) Live field editing is limited to
     the company stage (the one field with a write
     endpoint); other field rows render read-only in the
     live record panel, though the row component's
     edit-in-place is built and graded in the harness.
     (e) Adapter promotions: a field named "domain" is
     rendered as the Links type's domain kind, and the
     contacts object's text-array "emails" field as the
     Emails type; both are presentation mappings over
     unchanged wire data. (f) The sidebar list item gains
     a neutral "count" badge tone for census counts
     (object totals), backwards-compatible with Stage 1's
     alert form, which remains the default for unread
     counts. (g) The companies table's tutorial banner is
     a reference surface banner, evidenced in the harness
     only; the live table omits it. (h) The live record
     panel's tab set is Timeline and Notes; per-record
     Tasks and Files tabs await their data wiring.
222. **Stage 2 live-verification correction: the Currency
     wire shape.** End-to-end verification of the shipped
     Stage 2 build found the opportunity create path
     sending Currency as {amount, currency}, which the
     server rejects ("invalid cell value"). The wire shape
     is {micros, code} — the same shape the adapter already
     normalises on read. The create path now sends that
     shape; verified live by creating an opportunity row
     and reading its stored cell back.
223. **Stage 2 live-verification correction: relation
     resolution from database views.** The row relations
     map is not an array of bare ids: each entry is a
     variant object carrying the linked record's label and
     target id, while the relation cell itself carries the
     bare ids. The Stage 2 adapter now prefers the cell's
     ids and resolves names from both the relations map's
     labels and the caller's name map (previously it read
     the relations map as ids, which would have rendered
     object values as record names). Verified live against
     a company–contact–opportunity chain created through
     the API on the shipped build.
224. **Stage 1.2: drag-to-split — the primary deliberate
     pane open (Shaw's approval, 2026-12-08).** Beside the
     swap default (entry 215), a member now opens a second
     page by dragging one toward the right half of the
     screen — the visible, physical gesture Shaw approved
     over the invisible modifier paths. The interaction, as
     built: (a) sources are the pane-sidebar rows, the
     content-area item rows that open an item page (inbox
     entries, search results), and each pane's own header
     (its title bar, excluding the header's buttons and
     fields). Rows that open an in-surface panel rather
     than a page — the CRM record rows — are not sources:
     they name no pane. (b) A press becomes a drag only
     after travelling 8px; below that it stays a click or
     a text selection. While a drag is live, a ghost chip
     follows the pointer with the page's name, and
     entering the right half of the content region lights
     a drop zone over that half — the zone is the
     commitment signal; releasing anywhere else cancels
     with no navigation change. Text selection is
     suspended only while a drag is live. (c) A drop opens
     the dragged page at the right: from one pane it
     becomes the second; with two or more panes open it
     replaces the rightmost pane's content. Drag-created
     splits are two-up by construction — a drag never
     grows the count past the split and never raises the
     pane-limit notice; the deliberate paths of entry 215
     keep their own behaviour and limit. An item already
     open is focused, per the standing one-item-one-pane
     rule. (d) Collapse: closing the right pane as before,
     or dragging its header back onto the left pane, which
     closes it and returns to the single left page.
     (e) Touch follows the same pointer events: rows keep
     vertical scrolling (a scroll cancels the drag through
     pointercancel, without a drop) while horizontal
     movement drags; the header is a pure handle. The
     context menu's "Open in new pane" remains the
     non-drag equivalent, and the keyboard paths are
     unchanged. One supporting repair: Stage 2's stylesheet
     replacement had dropped the legacy rules the shell's
     JSX still uses for the content region, leaving panes
     stacked in a content-width column; the pane geometry
     (content region, pane row, pane columns, notice bar)
     is restored here in token terms, because the drop
     zone's right half and the two-up split both depend on
     it. Card 1's behaviour text and acceptance criteria
     now name drag-to-split as the primary deliberate open;
     its fidelity grade is unchanged (B light / B dark,
     entry 216) — the ghost and drop zone are transient
     interaction chrome with no reference crop, verified
     by live drag simulation instead.
225. **Restyle pass: Inbox, Files, and Search restored to
     the token system (Shaw's approval, 2026-12-08).**
     Stage 2's stylesheet replacement (entry 217) dropped
     the legacy class rules the pre-library panes still
     render with; entry 224 restored the shell geometry
     only. The three surfaces named by Shaw rendered
     unstyled: their classes (surface, entries, entry,
     entry-main layout, muted, error, tabs/tab, unseen,
     entry-actions, hint, search-box, upload) had no rules
     in the shipped CSS — confirmed against the live
     bundle, where only entry-main's drag touch-action
     survived. The rules are restored in apps/ui/src/
     styles.css, ported from the pre-Stage-2 stylesheet
     (git history, the parent of the Stage 2 commit) with
     every hard-coded value converted to design tokens;
     form controls are styled scoped to the containers
     that use them (tabs, entry-actions, search-box,
     upload) so component-library surfaces are untouched.
     No behaviour changed. Sibling panes sharing the same
     primitives (Documents, Tasks lists) regain the same
     rules, as they had them before the replacement.
     Also closed: the card 31 search field's placement
     variants (cmp-search-pane, cmp-search-settings)
     shipped as class hooks with no rules; pane now
     resolves to full width, settings to natural width
     with a 220px floor, per the card's two placements.
     Out of scope and still open, recorded for a later
     pass: other legacy classes dropped by the same
     replacement (signin, overlay/menu, thread-read,
     theme picker, keymap) belong to surfaces outside
     this pass.
226. **Declared color-scheme per theme (Shaw's report,
     2026-12-09).** Shaw, viewing the harness on his
     phone (device in dark mode), saw the light panels
     render dark; on desktop the same page was correct.
     Reproduced by emulation: at mobile width under both
     colour schemes the light panel computes to its light
     values — the page was not flipping; the phone's
     browser layer was darkening undeclared content.
     The token layer declared no color-scheme anywhere,
     which is the signal browsers use to decide a page
     handles its own themes. tokens.css now declares
     color-scheme: light under [data-theme="light"] and
     color-scheme: dark under [data-theme="dark"], which
     is also what themes native scrollbars and form
     controls per panel. The declaration covers the
     product shell as well as the harness, since both
     resolve tokens through the same [data-theme]
     subtrees. Device-side confirmation is Shaw's reload.
227. **Protocol views extracted; TypeScript wire types are
     generated, never hand-mirrored (D6, Shaw approved
     2026-12-10).** The server's HTTP responses were assembled
     by hand in the HTTP layer — some 150 ad-hoc JSON
     constructions — while the UI kept its own hand-written
     copies of the same shapes in its API client. The copies
     drifted twice in one build stage (entries 222 and 223:
     a currency wire shape and a relation-entry shape, both
     discovered by live probing, not by any compiler). The
     response shapes now live as typed structs in
     intendant-core-protocol (a views module, one struct per
     response, conversions from the domain records beside
     them); the HTTP layer serialises those structs and
     assembles no JSON of its own. TypeScript types for the
     UI are generated from the Rust structs with ts-rs
     (optional, behind a feature; audit entry 2026-12-10)
     into apps/ui/src/api-types.ts, and the API client
     consumes the generated types under its historical
     names. A drift gate (scripts/check-api-types.sh, run
     by check.sh) regenerates the file and fails if it
     differs. Wire compatibility was verified two ways:
     shape-pin tests on the views whose serialisation is
     not a plain field copy (tagged resolutions, restore
     elision, comment anchors), and a golden-response diff:
     28 live endpoints captured before the change and
     re-captured after, compared as parsed structures.
     Honest limits, recorded rather than smoothed over:
     payloads the protocol deliberately carries opaquely
     (cell values inside a row, a layout document, presence
     detail) are typed as unknown in the generated types,
     and the shell narrows them at its own boundary; the
     export/import manifest shapes ride on the domain
     records, which received the same generated treatment.

228. **The frontend framework decision is reversed by the
     product owner: the UI is being ported from React/TypeScript
     to Leptos (Rust, client-side rendering), spec decisions
     D0–D7.** The port proceeds under the swap spec's defaults:
     CSR only; Leptos pinned to the 0.8 line; Trunk as the build
     tool; a branch-and-port with the React UI feature-frozen
     and a single cutover at full acceptance (no graded card
     below its current grade; total bundle budget 180 KB
     gzipped). Stages 3–6 and the witness cards are built once,
     in Leptos, after cutover. Phase 0 (feasibility spike)
     verified the toolchain end to end on the build host
     (wasm32 target, Trunk), the production CSS carried over
     unchanged, and a 200-row table with one signal-bound cell
     updated exactly that cell per tick in a real browser.
     Phase 1 rebuilt the grading harness in Leptos at
     apps/ui-leptos (a standalone crate until cutover) with the
     same DOM contract as the React harness, and ported the
     Stage 1 primitives (cards 9–17: buttons, create
     affordance, kebab, avatar, pills, chips, empty states);
     cards 1–8 render an explicit not-yet-ported state until
     their port lands. Harness bundle at Phase 1: ~81 KB
     gzipped total. Two port facts worth keeping: the icon set
     is carried as a static path table injected as svg inner
     HTML (identical rendered DOM), and a Leptos mount handle
     must be kept alive for the page's lifetime — dropping it
     disposes the app.

229. **Leptos port Phase 2, first half: the Stage 1 shell
     compositions are ported (cards 1–8)** — icon rail,
     workspace switcher, sidebar groups, pane sidebar, settings
     sidebar, top bar, breadcrumb trail, record tab bar, and
     the create menu modal, in apps/ui-leptos/src/shell.rs. The
     harness now renders all 17 Stage 1 cards with no
     not-yet-ported states. Verified in a real browser: tab
     switching, the switcher menu opening and closing on
     outside mousedown, and the modal's full behaviour — search
     filtering with the confirm button renaming to the filtered
     selection, the Enter/confirm pick path, and the
     click pick path. Port facts: Leptos 0.8 callbacks require
     Send + Sync closures, so the modal's shared helpers live
     behind Arcs; a Leptos harness Card renders its body once
     per theme panel, and the panel's theme reaches card bodies
     through context (card 7's button opens the modal under its
     own panel's theme, as the original harness does).

230. **Leptos port Phase 2, second half: the Stage 2 CRM core
     loop (cards 18–38) is ported, completing the component
     port.** The React harness2 fixtures are mirrored
     value-for-value (companies, people, deals, tasks,
     pipelines). New modules in apps/ui-leptos: crm.rs (the
     field/record model, the single FieldValue renderer, the
     text/search/select inputs and per-type field editor, the
     view system — filters, sort, field visibility — and the
     aggregate footer) and crm2.rs (data table, board card and
     kanban board, record header/groups/rows/relations, record
     page layout, slide-over and the record side panel, the
     create-record panel whose form is generated from field
     definitions, the unified composer with mention/command
     popovers, the rich text body and block editor, and the
     CRM sidebar). Field values ride as serde_json values in
     the D6 wire shapes (a currency is {micros, code}; a link
     is {domain}; a relation is a list of {id, name}), so the
     port consumes the same contract the protocol views define
     rather than a second hand-mirror. Formatting the React
     version delegated to the platform (Intl) is hand-rolled
     here: currency with symbol map, thousands grouping and
     the whole-number rule; dates by a civil-from-days
     conversion in UTC, which is the basis the reference
     captures were taken on. The rich text body preserves the
     reference renderer's lazy mention semantics (a mention
     ends at the first following boundary). Verification is a
     Playwright assertion suite over the served harness: all
     38 cards present, the companies table renders its
     currency cells and the aggregate footer computes the
     reference totals, kanban columns carry their stage
     totals, the select dropdown, composer popovers, side
     panel and create panel all open and close as specified,
     and the run reports zero page errors; the Stage 1 suite
     was re-run against the same build and stayed green.
     Grades hold at the React build's levels (B in both
     themes; cards 28 and 35 B in light, their dark forms
     still provisional for the same reason as in React — the
     reference never evidenced them). Port facts recorded for
     the phases after this one: (a) an optional Leptos prop
     typed Option<T> takes T at the call site, not Option<T>;
     forwarding an Option into one is a type error, so
     components branch on the Option and render the prop only
     when present; (b) a document-level event listener that
     outlives its component fires on disposed signals and
     traps the whole application — found live when the create
     panel's select field listener fired during the panel's
     own closing mousedown; every persistent listener in the
     port (kebab menu, workspace switcher, select field, view
     bar, slide-over) now carries an atomic alive flag cleared
     on cleanup and checked before any signal is touched, the
     listener itself still forgotten by design; (c) repeatable
     view slots (a slide-over footer, a record page's tab
     body) are typed as an Arc'd view factory, because a
     Leptos AnyView cannot be rendered twice and a plain
     closure converted to a children value is consumed by its
     first render. Bundle, recorded as a Phase 4 risk rather
     than smoothed over: the full harness build (both stages'
     grading scaffolding included) measures 897,011 bytes of
     wasm (about 369 KB gzipped) plus about 7 KB gzipped of
     JS glue — over the 180 KB gzipped budget that Phase 4
     sets for the shipped application. The budget applies to
     the cutover bundle, which excludes the harness; how much
     of the gap is scaffolding versus library is a Phase 4
     measurement, and closing it is Phase 4 work.
231. **Leptos port Phase 3, first slice: the application
     shell.** The protocol views in core-protocol now derive
     Deserialize alongside Serialize (and the three domain
     types the views embed — the CRM timeline entry, the
     calendar booking outcome, the mail thread view — carry
     the same derive), so the Leptos UI deserializes API
     responses into the very structs the server serializes:
     the compiler-checked contract now holds on the client
     side too, and the generated-TypeScript drift gate passes
     unchanged, proving the wire format did not move. On top
     of that, apps/ui-leptos gains a typed API client (every
     endpoint the React api.ts carried) and the application
     itself: sign-in with the development code flow, workspace
     creation, the shell with swap-by-default navigation,
     drag-to-split, the pane-beside-the-rail composed per
     surface, the full keyboard contract (command menu,
     go-to sequences, keymap overlay), the Inbox, Files and
     Search panes working against the live API, and the
     remaining panes present as stubs behind their final
     signatures for the slices that follow. The app mounts at
     ?app until the Phase 4 cutover; the harness stays the
     default route. Verified live against a second server
     instance serving the Leptos bundle (the production
     instance untouched): the complete sign-in-to-shell flow,
     rail and sidebar composition, swap navigation, search
     collapse, command menu, keymap overlay and create menu,
     with zero page errors, and both harness assertion suites
     still green on the same build. Port facts recorded:
     (a) Leptos context values and stored view closures must
     be Send + Sync even in a single-threaded CSR build, so
     the shell's navigation handlers are Send + Sync Arcs and
     travel to the panes as props rather than context, and
     the layout-save debounce state (a browser timer and its
     closure) is kept in thread-locals the handler consults;
     (b) bare text in view markup is tokenized at
     punctuation — a hyphenated label renders with spaces
     around the hyphen — so any label whose punctuation
     matters is written as a string literal.
232. **Leptos port Phase 3, second slice: Documents, Tasks,
     Databases.** The three panes are ported with their Stage
     2 adapters: the wire-to-component translation the React
     shell performs for databases (server type names mapped
     to the registry's, the emails field rendered as Emails,
     a domain field as the Links domain kind, relation cells
     resolved against the row's relations map, currency cells
     normalised to micros plus code) is reproduced function
     for function, and the Databases pane drives the same
     ViewBar / DataTable / AggregateFooter components the
     harness graded. The Tasks pane's board form drives the
     KanbanBoard with the staged status/priority field
     definitions. One port behaviour differs from React by
     construction: the data table and aggregate footer are
     remounted when the hidden-field set changes (their
     component contracts take fields by value), where React
     re-renders them in place; selection and sort travel as
     signals and survive. Verified live on the second
     instance: document create/edit/save/comment, task
     create/advance/board, database create with its starter
     fields and row add, zero page errors.
233. **Leptos port Phase 3, third slice: Messages, Mail.**
     Both panes are ported against the live API: channel
     create/join, message send with mark-read, reactions,
     thread open; mail account connect/disconnect with stream
     rows and backfill, thread read, draft create/approve/
     send, and the classification sensitivity control. The
     mail pane's data rides the domain types the protocol
     views embed (connections, streams, threads, drafts), and
     its enum fields (connection state, stream state, message
     direction, sensitivity) render through their serde wire
     strings — the same strings the React pane rendered from
     the generated types. Verified live on the second
     instance: channel creation and selection, a sent message
     rendering in its space, the mail pane's empty state, a
     simulated account connecting, and a draft saved against
     it, zero page errors.
234. **Leptos port Phase 3, final slice: Calendar, CRM,
     Imports, Export — the shell and all thirteen panes are
     now ported.** Calendar: account connect, event list
     with cancel, booking-link create, per-link slots, guest
     booking, pause/resume. CRM: the gated setup state, the
     companies table/board with the shared view system, the
     record side panel (fields, stage edit, linked people
     and opportunities, timeline), people and opportunities
     tables, pipelines, the enrichment review queue, and the
     create panel for all three objects. Imports: the staged
     Plan with preview, execution, undo and the failure
     report. Export: plan assignment, entitlement status,
     and the export run with verify, download and delete.
     Verified live on the second instance (calendar connect
     and booking-link creation; CRM setup, company creation
     through the panel, and the record panel opening on the
     new company; the imports and export surfaces), with the
     earlier slices' suites and both harness suites re-run
     green and zero page errors. Port decisions and
     divergences recorded with this slice:
     (a) The shell's stored pipeline shape carries a stage
     list; the first slice's port of that shape had dropped
     the field, so pipelines created in the CRM pane lost
     their stages on the way to storage. Restored, with a
     default for values stored without it.
     (b) The reference record panel passes a rename /
     duplicate / delete menu into its icon cluster; the
     ported cluster has no such slot, so the panel omits the
     menu. The cluster's previous / next navigation is
     carried in full.
     (c) The ported full-page empty state's call-to-action
     button carries no handler of its own; the CRM gated
     state therefore renders its working setup button
     beneath the empty state rather than through it.
     (d) The record header's last-interaction line and the
     timeline entries use the port's shared date formatter
     ("Dec 11, 2026, 5:30 PM") where the reference renders
     the platform locale string ("Dec 11, 2026 at 5:30 PM").
     Same instant, same precision; the wording differs.
     (e) Pausing or resuming a booking link leaves the
     link's local paused label stale until the next load —
     the reference ignores the returned link the same way,
     so the port keeps the behaviour rather than improving
     on it silently.
     (f) The record panel's layout crosses the slide-over's
     repeatable-children boundary through a take-once cell:
     the panel's open signal never toggles within one
     instance's life (the surrounding closure rebuilds the
     panel per record), so the layout renders exactly once
     per instance.
     (g) Bundle: with the full application and both
     harnesses in one build, the shipped wasm now measures
     about 798 KB gzipped, against the cutover budget of
     180 KB for the application alone. How much of that is
     harness scaffolding versus library and application
     code is the opening measurement of the cutover phase;
     the gap is recorded here so it is not discovered there.
235. Leptos port Phase 4: cutover, shipped at the measured bundle size under a re-baselined budget. (a) The product owner decided on 2026-12-12 to ship the cutover at the measured size and re-baseline the budget in this ledger. The swap specification's ceiling of 180 KB gzipped had been set at one and a half times the previous UI's bundle, before a full build of this application existed to measure. The shipped build measures wasm 1,959,863 bytes raw / 730,643 gzipped plus JS glue 8,347 gzipped, about 739 KB gzipped in total (an earlier scratch app-only build measured about 704 KB; the in-tree shipped build is the authoritative figure). The composition analysis stands: 92 percent code, no name section, the internationalisation data tables in the dependency tree already dead-code-eliminated before shipping, and the framework's server-function chain a hard dependency of the framework crate in this version — rebuilding without the framework's default features produced a byte-identical bundle, so no tuning path to the old ceiling exists. Bundle size is from here a figure reported at each stage landing, not a gate. (b) The flip: the crate's entry point mounts the application unconditionally in the shipped build. The grading harness remains in the tree behind a harness cargo feature — a harness build serves it by default, with the application at ?app, exactly as the port was exercised through Phase 3 — and is not compiled into the shipped bundle; both feature states were compile-checked, and the shipped wasm was verified to contain no harness code. An index-harness.html entry carrying the feature selection keeps the harness build reproducible from the tree. (c) Cutover verification and landing: all four application suites plus a root-path variant pass against the shipped bundle with zero page errors, and both harness suites pass against the harness build; the leptos-port branch is merged to main and the live service redeployed on the Leptos bundle, the previous bundle preserved alongside it for rollback.
236. UI modernization pass (product owner's direction, 2026-12-12: the shipped build should look like a modern application). A design pass over the token layer and component styles; no behaviour change. (a) Tokens rebuilt on the design canon: surface ladders with real steps (light: rail and sidebar greys under a white content ground; dark: the frame darker than a graphite content ground, overlays one step above), borders demoted to hairlines at 8 percent opacity with a stronger edge reserved for fields, selection states carrying an accent wash, layered soft shadows, radii one step rounder. Token names are unchanged, so components pick the new values up untouched; new tokens are accent-hover, accent-wash, and focus-wash. (b) Components: primary buttons gain depth (layered shadow, inset highlight, deeper hover state) and secondaries become raised white buttons; board columns are borderless wells and their cards float on shadow alone; tables lose their vertical dividers (horizontal only, per the canon) and their headers go quiet uppercase; inputs and selects keep their edge and take a soft focus ring; menus take the larger radius; empty-state art sits in a soft disc. (c) Markup fixes for pieces that had no styling at all: the theme picker is now a segmented control (the native select and the "now:" debug readout are gone), the sign-in page is a centred card on the frame tone, the labelled selects in the legacy panes take the field treatment, and the CRM empty state's action composes inside the block instead of floating beneath it. (d) Verification: the live-application suite and both harness suites pass with zero page errors, and the showcase captures were re-taken against the new values. Shipped bundle after the pass: wasm 730869 bytes gzipped plus JS glue 8347 gzipped, about 721 KB gzipped in total.

237. Wave 0 of the page-by-page audit plan (the audit and its waves
     live in the product owner's planning files): stop-the-bleeding
     fixes to the shipped Leptos UI. (a) The command menu and the
     keymap overlay gain their first styling: a shared overlay
     treatment in components.css (scrim, raised card, grouped rows,
     key chips, a real close button), the command menu's search
     input takes focus on open, and arrow keys move focus among its
     rows. Before this both overlays rendered as unstyled document
     HTML at every width. (b) The responsive shell: below 900 px the
     sidebar column yields its room to the pane, and rail tooltips
     are suppressed on hover-less devices; these are the UI's first
     media queries. (c) The sign-in workspace picker: a new
     GET /api/workspaces route over the domain layer's existing
     list_my_workspaces, a WorkspaceListView in core-protocol (the
     generated TypeScript types were regenerated and the drift gate
     passes), and the sign-in flow now lists the account's
     workspaces after redeem, with workspace creation kept below
     them; before this a returning account was funnelled into
     creating a new workspace. (d) Create actions now create: the
     create menu and the command menu create documents and tasks
     through the surfaces' own create endpoints and open the owning
     surface at the new record (documents), where before the create
     menu only navigated and created nothing. A divergence found on
     the way is recorded plainly: the generic POST /api/items
     creation does not surface in the Documents or Tasks lists;
     surfaces own their create endpoints, and the menus now use
     them. Shipped bundle at this landing: wasm 701,036 B gzipped +
     JS glue 8,601 B gzipped, about 710 KB total (reported, not
     gated, per entry 235).

238. Wave 0 correction, same evening: the overlay layer sits at
     z-index 90, above the rail column (70) and the slide-over
     (80) and below the create modal (100). At phone width the
     command menu card spans the rail strip, and the rail was
     painting over its left edge; verified by hit-testing and by
     capture after the change.

239. Wave 1 — pane chrome rehabilitation (audit plan Wave 1;
     the Documents editor chrome is included on the product
     owner's direction, 2026-12-13). The pre-library panes
     rendered their forms, buttons and section structure as raw
     browser controls on legacy classes. (a) A pane-chrome layer
     in the legacy stylesheet now gives every native control
     inside a pane surface the component library's treatment on
     the same tokens: buttons take the secondary treatment (a
     .primary variant carries the primary treatment), inputs,
     textareas and selects take the field treatment with the
     soft focus ring, labels stack their fields, section headers
     take the type scale, control rows (.row, .composer) become
     flex rows, plain lists (.list) and entry openers become
     full-width row buttons, counts take a badge pill, notices
     render as accent-wash panels, and message reaction buttons
     take a small chip form. The rules are scoped to the pane
     surface and guarded so library components keep their own
     rules; the pill contexts (view tabs, entry actions) are
     re-asserted at higher specificity, and the search box's
     button is styled as its box's primary action. (b) Markup:
     six bare empty-state paragraphs became composed empty
     blocks on the raised surface (Inbox, Files, Mail accounts,
     Mail threads, Calendar accounts, Calendar events); nine
     main-action buttons gained the primary treatment (Documents
     new + save, Tasks create, Messages create channel, Mail
     connect account, Calendar connect calendar, Imports stage +
     execute, Export run); entry main blocks now grow so row
     actions pin to the right edge. No function changed; the
     exit criterion — no native browser button or bare input
     visible on any pane — is verified by fresh captures of
     every pane in both themes with zero page errors.     (c) A defect class found by this wave's verification,
     unrelated to the chrome: the live verification script
     began reporting a wasm trap (RuntimeError: unreachable)
     that step-level bisection localised to closing the
     command menu. Root cause, established against the
     framework's own source: writing a disposed signal is
     safe in this framework version, but READING one traps —
     and the command menu's focus timeout is a forgotten
     one-shot closure that reads its input ref 30 ms after
     opening, by which time a fast close has already disposed
     the component. The closure now checks an alive flag
     cleared on cleanup before touching the ref. The same
     read-after-disposal hazard sat at every pane's load entry
     point (completions of in-flight actions call load, whose
     first act is reading the pane's state), so every pane's
     load now checks the same flag first, the messages spaces
     load checks it inside its future before reading the
     selection, and the sign-in completions received the same
     guard while that file was open. Verified fixed: the
     previously trapping script runs clean, a step-level run
     shows zero errors at the formerly trapping step, and a
     stress run (12 command-menu open/close cycles inside the
     focus window, 36 rapid pane swaps) reports zero page
     errors. Bundle at this landing: wasm 702,601 B gz + JS
     glue 8,601 B gz ≈ 711 KB gz total (reported, not
     gated, per entry 235).

240. Phase A — foundations (2026-12-13, commissioned by the
     product owner from the path-to-done list written the same
     day; the audit waves are re-sequenced from here, the
     witness layer next). (a) Store resilience: the PostgreSQL
     store held one connection for the process's life, so the
     2026-12-12 database restart left the application serving
     pages with a dead data layer until the service was
     restarted by hand. Every store operation now runs through
     a single retry path: a closed connection is replaced and
     the operation retried once before the store reports
     unavailable (safe: a dead connection means the interrupted
     work was rolled back, and the boundary's writes are
     idempotent record writes); a poisoned lock is recovered
     instead of panicking. A health endpoint (GET /api/health,
     no auth) answers from a real store probe read. Proven
     live: the database was restarted under the running
     application and it answered health and a sign-in request
     immediately after, with no application restart. A
     fifteen-minute health watch now checks the live service
     and reports only on failure. (b) Record writing: the
     set-cell endpoint (POST /api/databases/rows/{id}/cells)
     has existed since the databases package; an earlier audit
     claim that no row-update endpoint existed was wrong (the
     probing used REST verbs against the rows route) and is
     corrected here. What was missing was the interface calling
     it: the CRM record panel's general fields are now editable
     and commit through the endpoint, with editor values
     converted from the display shapes to the wire's tagged
     cell shapes (the domain field writes as a Url cell).
     Observed domain behaviour, recorded not changed: setting
     the system position field returns success with the value
     unchanged. (c) Pipelines: the domain gained a workspace
     pipeline list and the transport a GET /api/crm/pipelines
     route; the CRM pane and the sidebar now read pipelines
     from the server, and the device-local list the shell used
     to keep is deleted. (d) The generic creation route
     (POST /api/items) is removed from the transport — its
     creations never surfaced in the owning surfaces' lists
     (entry 237); creations go through each surface's own
     endpoint, and the domain's substrate creation remains for
     the protocol layer. (e) Sign-in delivery is deployment
     configuration (SIGNIN_DELIVERY: dev, log, webhook; the
     webhook mode posts the code as JSON to SIGNIN_WEBHOOK_URL
     with a minimal plain-HTTP client — no TLS in the standard
     library, so the webhook is a trusted local bridge). The
     code response's code field is now optional and is present
     only in the development mode; the log mode was verified on
     a scratch instance (response carried no code; the code
     appeared in the server log only). Switching the live
     deployment off the development mode remains the owner's
     release call. (f) The sign-in code request limit rises
     from 10 to 30 per hour and the refusal now states the
     limit; with five attempts per code and a three-minute
     validity the brute-force surface is unchanged in kind.
     (g) Development data: the verification passes had created
     22 test accounts and 90 workspaces in the live database;
     all were removed in one swept transaction (a full backup
     table, records_backup_20261213, was taken first). What
     remains is the owner's three accounts and workspaces plus
     one unattributed demo account and its workspace, kept and
     flagged. Going forward, verification uses one seeded test
     account and cleans up after itself. Shipped bundle
     measured at this landing: wasm 699,084 B gzipped + JS
     glue 8,601 B gzipped, about 708 KB gzipped total
     (reported, not gated, per entry 235).

241. Phase B transport — the agent layer's first wire
     (2026-12-15). The M4 domain (personas, sessions, gates,
     approvals, standing approvals, routines) had no transport;
     this entry records its HTTP surface. (a) Protocol views:
     Persona, AgentCredential, IssuedAgent (the one-time secret
     rides only this response; the domain stores its hash),
     AgentSession (plan, transcript, changed items), Approval
     Request, both Standing Approval kinds, Routine, Routine
     Run. A scope renders as its surface map with level names;
     plan params stay serde_json::Value with an explicit TS
     type, following the RowView precedent. (b) Routes live in
     the M5 router; its dispatch set gains agents, approvals
     and routines. Route shapes mirror domain functions one to
     one; invoke derives the plan server-side from the
     instruction via plan_from_instruction, the runner
     contract's template language. (c) Creating an agent mints
     and registers an agent actor (a new public domain fn
     wrapping the messaging registry's private path) and
     issues its credential in one call. (d) Scope presets on
     create bodies resolve unknown or absent names to Read
     Only — a malformed body narrows, never widens. (e) Two
     transport-side values are computed from the transport's
     clock because the domain takes them as parameters:
     standing-approval expiry (days, default 30) and a
     schedule trigger's first run. (f) call_target gains a
     fallback set (to, path, title, name) after the original
     id-shaped keys: a mail send's Approval Request previously
     presented an empty target, and the approval card's
     contract is action, target and reason. (g) Approval
     expiry stays at the domain's recorded one hour; the
     design brief's 72-hour recommendation is NOT adopted —
     recorded here as an open divergence for the owner.
     Verified end to end against the live deployment
     (verify-phaseB-api.py): agent creation and credential
     listing, a Read Only persona cap refusing a write and the
     refusal recorded as a tool error while the session
     completes, a gated mail send parking and resuming on
     approval, a decline skipping the call, standing cover
     running a session without parking, steer and stop, and a
     routine running, logging, taking cover and disabling.

## 242. Phase B pass 2: the witness surfaces in the UI — and a credential-clobbering bug they caught (2026-12-15)

The Agents surface, the Session view and the Approvals queue
are built in the Leptos UI and verified live (Playwright,
zero page errors): an approval decided in the queue
completes the session it parked; the session view shows the
step trail as the primary column with the plan, changed
items and any pending approval in place; the Agents surface
carries agent creation (the secret is shown once), standing
approvals per gate class, personas, invocation and the
session list. Bundle: 808 KB gz of wasm (708 KB at Phase A)
— reported, not gated (ledger 235).

The verification caught a pre-existing M5 domain bug of the
serious kind. `dispatch_as` ended by saving the caller's
credential object as the "touch" that updates last use.
Session execution dispatches under a SYNTHETIC credential
— label "session", the session's effective scope, an empty
secret hash — that shares the real credential's id, so the
first call of the first session run overwrote the agent's
stored credential: the label became "session", the granted
scope was replaced by that session's effective scope (a
persona-capped run would have narrowed the agent
permanently), and the secret hash was wiped, after which
the agent's secret could no longer authenticate an external
call. The Agents list showing every exercised agent as
"session" is what surfaced it. Fix: the touch now loads
the stored record and updates only its last_used_at;
regression test `session_run_never_clobbers_the_agents_credential`
(wp21). Workspaces where sessions ran under the old code
may already hold clobbered records; on this box those are
only the programme's own verification workspaces, swept at
landing.

## 243. Phase B pass 3: the live floor is Home (2026-12-15)

The floor (brief section 2) is built and is what the app
opens on: the first-run layout's single pane is now Home
(saved layouts restore as saved — the layout contract is
unchanged), Home sits first on the rail, and its structure
pane carries the four zones with live counts. The floor
itself shows Needs you (approval cards, decidable in
place), Working now (live sessions with their latest
step), Just finished (the last eight settled sessions with
their result or failure), and Standing work (routines with
their trigger and last run; a row opens the run's session).
It refreshes every five seconds while mounted. Verified
live with a fresh account: opens on the floor, zones and
empty states render, seeded work appears by poll, a
decision taken on the floor completes the session and the
session lands under Just finished — zero page errors.

## 244. Phase B pass 4: presence and the visible cursor (2026-12-15)

Attribution first: sessions now name their agent by its
credential label everywhere they appear — the session view's
header and the floor's session rows (falling back to a
shortened id when no credential matches). The cursor
(brief section 3, recommended default: on, with a
per-member mute) rides the latest step of a live session in
its session view: a flag reading "<agent> is here" under
the current trail entry, moving as the session advances on
the existing three-second refresh. The mute is a header
toggle stored per browser profile; the flag is gone when
muted and the toggle offers it back. Verified live on a
gate-parked session: flag present with the agent's label,
header attribution correct, mute hides it — zero page
errors. The item-scoped collaborative presence from M5
(documents, canvases, calls) is untouched; the floor's
Working now zone is the witness-side presence surface.

## 245. Phase B pass 5: replay and the why-panel (2026-12-15)

Two brief section 3/6 deliverables in the session view.
Replay (recommended default: act-level step-through): a
settled session offers Replay; the trail then reveals one
entry at a time with Prev/Next and a step counter, the
plan column counts acts applied up to the current step,
and Exit replay restores the full record. Why-panel: the
session view's side column now answers, from the record
alone, why the work ran (invoked directly, for a task, or
started by a named routine), under what boundaries (the
persona cap by name, and the effective scope the session
was invoked with — AgentSessionView gained effective_scope
for this), and what was decided on the way (every gate,
approval request, decision and steering entry from the
transcript, verbatim). Verified live on a session with a
real gate decision: origin, scope line and the approval
decision all render; replay hides later entries, advances
one step at a time, and exits clean — zero page errors.

## 246. Phase B pass 6: the Routines surface (2026-12-15)

The witness cluster is complete on the rail: Home,
Approvals, Agents, Routines. The Routines pane follows
the brief section 5 creation order — name, agent and
optional persona cap (define), instruction (content),
trigger and grant scope (boundaries) — and each routine's
detail carries pause/resume, Run now, its standing
approvals with grant/revoke, and the run log; a run row
opens the run's session view. The floor's Standing work
zone now has its full surface behind it. Verified live
end to end in the browser: routine created through the
form on an hourly schedule, standing cover granted for
the mail gate, a manual run completed and logged, the
routine paused from the list — zero page errors. (One
check in the first verification run read the page before
the post-grant reload landed and reported the grant
missing; a slower diagnostic pass confirmed the grant in
place — a script timing artifact, not a product defect.)

## 247. Phase B landing (2026-12-15)

Phase B (path items 9-16) is landed: publish repo main
720bb25. Gates: scripts/check.sh exit 0 on BOTH toolchains
(VM Nix 1.94.0 and rustup stable 1.100.1), 574 tests
passed, 0 failed — the count reconciles as Phase A's 573
plus the wp21 credential-clobber regression test. Getting
there took a formatting pass over the Phase B edits and
four test updates for the B13 default change (wp8 in
entry 243; wp31_shell, server_smoke and wp31_http at
landing — each asserted the old inbox first-run layout;
the product change stands, the tests now encode it).
Housekeeping: the Phase B verification accounts are swept
(backup table records_backup_phaseb_20261215; 503 records
deleted; the box is back to Shaw's three accounts plus
the kept demo workspace — 4 users, 4 workspaces, 1,129
records), and a post-sweep smoke against the demo account
reads every witness endpoint at 200. Live bundle: 853 KB
gzipped wasm, up from Phase A's ~708 KB — reported, not
gated, per the standing rule. CI: runs 47 (Wave 1) and 48
(Phase A) are now CONFIRMED success — the unauthenticated
API answered this time; run 49 for this landing was still
in progress when this entry was written. The runner
remains the deterministic simulated one and the surfaces
say so; no live model wire is claimed. Approval expiry
stays at the domain's one hour (entry 241) until Shaw
rules otherwise.

## 248. CI confirmation for the Phase B landing (2026-12-15)

Addendum to entry 247: CI run 49 for the Phase B code
head (720bb25) has completed with conclusion success.
With runs 47 and 48 also confirmed, no CI verification
remains outstanding for any landed head.

## 249. Phase C pass 1: Messages composition (2026-12-15)

Path item 17 (audit cards 39-40). The Messages pane was
still the scaffold: messages as plain list items with a
hex author prefix, a bare input for a draft, the
create-channel form as the pane's head. It is now a
composed chat surface: a channel column (unread badges,
directory joins, create form at its foot), a channel
header, message rows with an avatar initial, author line
and time, reaction chips and a thread affordance, and a
thread panel. The library Composer — built for card 32
and until now exercised only in the harness — does the
actual sending, in the channel and in thread replies.
Verified live end to end on a fresh account: channel
created, message posted through the Composer, reaction
counted, thread reply posted — zero page errors.

## 250. Phase C pass 2: Mail composition (2026-12-15)

Path item 19 (audit cards 42-43). The Mail pane's four
stacked form sections are now a three-column layout: a
folder sidebar (folders derived from the threads, with
counts; accounts and classification live there too), a
thread list whose rows carry subject, folder and last
activity, and a reading pane with the drafts and a
composed draft editor. Verified live: layout and folder
sidebar render, the simulated account connects, a draft
composed in the new card is listed — and sending it
produced a Sent thread that the reading pane opens with
its body rendered, zero page errors. (The simulated
provider seeds no inbound threads outside the domain
tests, so the send path is how a thread reaches the pane
live; the same population limit the audit recorded for
the reference build.)

## 251. Phase C pass 3: Documents completed + Files detail (2026-12-15)

Path items 18 + 23 (audit card 41 + the Files card).
Documents: the list-and-textarea pane is now a composed
editor — document list with updated times, a header
(title, updated line, fork provenance), the append-only
history panel with restore and fork per version (the
routes existed since S13; only the client and UI were
missing), a markdown export view, and the discussion on
the library Composer. The header states the sharing
posture plainly ("shared with the workspace"): this
domain has no per-document grant route, and no fake
share dialog was built. Files: rows open a detail view —
metadata (type, size, state, origin, version, upload
time, fingerprint), an image preview fetched through
the authenticated download route, the extracted-text
preview, and the sharing posture from the record
(workspace-shared, or inheriting its source item's).
Verified live on a fresh account: document created and
saved, discussion posted through the Composer, history
listed, restore applied, export rendered; a text file
uploaded, its detail opened, its extracted text shown —
zero page errors. Two shared helpers that lived in the
old Documents section (db_field_defs/db_records and
friends, used by the Databases pane) were preserved
through the splice.

## 252. Phase C pass 4: Real calendar (2026-12-15)

Path item 20 (audit card 44 — the audit's only F). The
connect-form-plus-list is now a calendar: a week grid
(seven day columns, today marked, events as timed
blocks) and a month view (42 cells, event chips,
overflow counts), with prev/today/next navigation, an
event editor, and a create form; connections and
booking links sit below. One backend addition: the
domain's edit_event had no HTTP route, so
POST /api/calendar/events/{id}/edit was added beside
respond/cancel, with its client fn. Verified live end
to end: event created onto the grid, opened, retitled
through the new route, month view rendered with the
chip — zero page errors. Two honest limits: the grid
buckets events by start day in browser-local time
(multi-day spans show on their start day), and
reminders do not exist in this domain — no reminder
store, no route — so the editor covers title and time
only and says so in its footer, rather than faking a
reminder control.

## 253. Phase C pass 5: Database creation flow and fields manager (2026-12-15)

Path item 22 (audit card 39, D; also closes feedback
item #2, the database creation flow). The name-only
create row is now a stepped card: template chips
(Blank, Tasks tracker, Contacts) that seed a field
list, a name step, and a fields editor (label, type,
remove per row, add). Creation with fields goes
through the existing create-with-fields route. The
detail view gains a fields manager: the live fields
with per-row rename and delete, and an add-field row.
Two backend routes were added over domain methods
that already existed (rename_field, delete_field):
POST /api/databases/fields/{id}/rename and
DELETE /api/databases/fields/{id}. Two lessons
recorded: field names are camelCase identifiers —
the domain rejects underscores, so the UI's slug
derivation now camelCases ("Due date" -> dueDate);
and the detail route's field list comes from
db_fields, which does not filter soft-deleted
fields (every internal consumer uses the filtered
live_fields), so the pane drops state == "Deleted"
when the detail loads rather than showing deleted
fields as live. The DataTable's add-column callback
no longer claims fields are fixed at creation; it
opens the fields panel. Verified live on a fresh
account: Tasks tracker template created with its
four fields, a row added, a field added, renamed,
and deleted with the table reflecting each step —
zero page errors.

## 254. Phase C pass 6: CRM full record page and real tabs (2026-12-15)

Path item 21 (audit card 38, C+). The record panel's
tabs are real now: Timeline and Related are wired to
the record_tab signal the layout already carried
(they were hard-coded to the timeline with a no-op
handler). The old Notes tab is gone — no record-notes
backend exists, and rather than fake one, the second
tab is Related: the record's actual associations,
rendered as the People and Opportunities relation
sections from the record's own links. A full-page
mode joins the panel: "Open full page" takes the
record view over the whole surface (the same composed
layout, rendered outside the side panel), and
"Back to panel" returns it. One gap ledgered, not
faked: there is no record-comments API, so the record
page has no comment thread. Verified live on a fresh
account: CRM set up, a company created (creation
opens its panel), full page opened, the Related tab
showed both relation sections, back to panel —
zero page errors.

## 255. Phase C pass 7: Search completed (2026-12-15)

Path item 24 (audit card 42, C-). The bare box and
flat list are now a search surface: scope chips for
the ten most useful item types, which compose the
query with the type: operator the domain's grammar
already supports (the full operator set — type,
status, priority, assignee, author, tag, inbox,
from, to, due, created — is listed as a hint before
the first search); results grouped by item type with
counts, the server's ranking kept inside each group;
and recent searches kept per browser (localStorage,
eight, most recent first) as chips that re-run on a
click. No backend change: everything here was
already in the search domain and its result view,
unpresented.

## 256. Phase C pass 8: Tasks completed (2026-12-15)

Path item 25 (audit card 45, D+). Tasks had list,
board and timeline forms but cycle-only status edits
and no detail. Now: clicking a task opens a detail
card with a rename field, status and priority
selects (replacing the Advance cycle as the way to
set an exact state), a due-date picker, a description
editor, the task's comments with the library
Composer, and delete. List rows show due dates and
an overdue marker. Projects gain their create form
on the surface. The backend work was routes, not
domain: the domain already had set_task_priority,
rename_task, set_task_dates and set_task_description
— none had HTTP routes; four were added, and
TaskView learned due_date/due_millis (the Task
record carried dates the view never surfaced).
set_task_dates writes both dates, so the dates route
reads the task first and preserves its start date.
One limit kept visible: a task's project is set at
creation; there is no reassign method in the domain,
so the detail shows the project but does not offer
to change it. Verification also surfaced a
pre-existing layout bug the new click target made
matter: the row-opener stylesheet rule
(.surface .entries button.nav { width: 100% }) was
applied to the rows' Advance button, crushing the
title block to zero width; row actions are plain
buttons in this UI, and the button's nav class came
off.

## 257. Phase C pass 9: Inbox richness (2026-12-15)

Path item 26 (audit card 33, B-). The inbox rows
already carried everything this pass needed; the
pane just did not show it. Each entry's meta line
now ends with its relative activity time (from the
entry's activity_at), snoozed entries show their
wake date, and a summary line above the list counts
the loaded entries and how many are unseen. Views,
keyboard triage and done/snooze/reopen were already
in place and are unchanged. Verification note: the
populated state could not be produced in this
environment — inbox entries are raised by another
member's action or by mail intake, the domain
explicitly raises no entry for a self-assignment
(apply_assignment_effects), and every verification
workspace here is single-member with a simulated
mail provider; the pane is verified live in its
empty state with zero page errors, and the new
rendering sits on the same row path the populated
inbox already used.

## 258. Phase D re-sequenced: CRM parity with the reference tutorial, workflows first (2026-12-16)

Shaw's direction, in two steps. First (2026-12-16
morning) he approved the workflows-first re-sequence of
Phase D proposed in the morning brief. Then he widened
it: "build our version such that it does every single
thing that the reference product does" — the reference CRM
tutorial video watched frame by frame on 2026-12-15
(the frame-by-frame watch record, kept outside
this repo) is the
parity checklist, not just inspiration for one surface.
And he corrected the brief's framing: the observation
"no run, run log, or transcript is ever shown
executing" is not a defect to beat — "that's the point.
This is being pitched as the CRM that just works.
Things move for you." So the product posture is:
the CRM surface stays clean and things move on their
own; the witness layer underneath (Phase B) is where
anyone who wants to check finds the run, the gate
answer, and the evidence. The acceptance test is
therefore behavioural, not theatrical: fire the
call-ended event in the live app and the deal actually
moves on the board, the record updates, and the run is
in the log — no cut, and no narration required.

Parity audit (verified in code, 2026-12-16). Exists:
companies table with the Lead/Demo/Customer stages
(COMPANY_STAGES), CRM pipelines with stages, stage
history, move_opportunity, the call.ended domain event,
event-triggered routines with watermark consumption
(process_routine_events), routines transport, agent
sessions with tool-call transcripts, discussion
comments (tasks/documents), mail drafts with
approve/send. Gaps, in build order: (1) nothing on the
server ever fires routines — no driver calls
tick_routines or process_routine_events, so "things
move for you" is false today; (2) the calls domain has
no HTTP transport at all, so no call can be created,
ended, or given a transcript in the live app, and the
record has no Calls tab; (3) routines have no
"only run if" condition; (4) the protocol vocabulary
has no way to read a call transcript or move a deal;
(5) no pipeline board (Kanban) or board/table toggle
in the UI, no drag-to-move; (6) pipelines cannot track
contacts in the UI flow; (7) no enriched summary on the
company record; (8) record page lacks Emails/Files/
Tasks/Calls tabs and a record discussion; (9) the
agent composer has no @mention of a company and no
company-scoped question flow. Phase D's remaining
items (import dialog, dashboards, settings shell)
keep their order after the parity build.

## 259. Phase D parity design: the self-updating core (2026-12-16)

Decisions for gap items (1)-(4), the core the rest
stands on. (a) A server driver thread calls a new
Domain::drive_routines every few seconds: for each
workspace it builds the owner's context, ticks schedule
routines, and processes event routines. Driver errors
log to stderr and never stop the server. (b) Routine
gains `condition: Option<String>` — the plain yes/no
question from the reference UI ("Was this a call with
a customer?"). For event runs it is evaluated
deterministically against the triggering object: for a
call, the answer is yes when the call is linked to a
CRM company or has a participant who is one; the
question, answer, and basis are written as a gate entry
at the head of the run's session transcript, and a "no"
ends the run as Skipped with the gate answer as its
summary — visible in the run log either way. This is
the simulated runner's honest evaluation: a domain
fact lookup, not a model judgement, and labelled as
such. (c) Plan binding: a plan parameter value equal
to "$event.object_id" is replaced by the triggering
event's object id when the run starts, so one template
serves every call. (d) Two protocol methods join the
vocabulary, both real domain calls: `call.transcript`
{call_id} returns the call's transcript text and its
recorded outcome; `crm.apply_call_outcome` {call_id}
finds the opportunity linked to the call's company,
reads the stage the call's outcome names, and moves it
through move_opportunity (stage history records the
agent as the mover), returning from/to and the outcome
line as the evidence. A CRM stage write is not in the
gate taxonomy, so it proceeds under scope — things
move — with the session transcript and stage history
as the witness. The call's outcome is simulated data
(the calls themselves are simulated in this
environment); the move it drives is real.

## 260. Phase D pass 1: the calls transport (2026-12-16)

The calls domain had no HTTP transport at all; the
parity build needs calls that can be created, spoken
into, and ended in the live app. Added: POST /api/calls
(start an instant call), GET /api/calls (the
workspace's calls, newest first, via a new list_calls),
POST /api/calls/{id}/guest (a meeting link is created
for the call and the guest joins through it with a
display name — the customer on a sales call),
POST /api/calls/{id}/utterances (the media seam:
note_utterance stands in for the stream a live adapter
would carry; any workspace member may feed it, which
is recorded here as the seam's deliberate limit),
POST /api/calls/{id}/end (end_call: attendance closes
and the recording, transcript, and summary artifacts
produce), GET /api/calls/{id}/record (the full
CallRecordView, via a new call_record_by_call). The
simulated summary's derivation is the media port's
own rule — attendance plus the segments whose text
contains "decided" or "agreed" — so a call's outcome
is authored by what was said on it, not by a field
anyone fills in.

## 261. Phase D pass 2: routines act as their owner; two scope-gated reads (2026-12-16)

The acceptance run surfaced three access facts, and
the fixes are decisions, recorded here. (1) The new
"Calls" surface joins the SURFACES registry (CRM was
already there), so the uniform scope presets cover
the new protocol methods; credentials issued before
this change carry scope maps without "Calls" and
must be re-issued to use call.transcript. (2) Member
access to a call record follows the unit-sharing rule
(get_call_record); an agent acting under a protocol
scope grant reads through call_record_for_scope —
authorization is the credential's scope, checked by
the dispatcher, with the workspace as the boundary.
Only the two new protocol methods use it. (3) A
routine's session now runs in delegate mode as the
routine's owner (session.delegate_holder = owner).
A routine is its owner's standing instruction — "the
CRM that just works" acts as you — so member access
rules (database standing, record sharing) apply to
the owner who configured it, while the effective
scope stays grant ∩ persona ∩ credential and the
gates keep answering to the session's own standing
approvals, which are keyed to the session, not the
acting identity. Before this, crm.apply_call_outcome
died on the database layer's per-item standing,
which an agent actor never holds; the alternative —
granting agents item standing — has no reachable
surface today and would scatter grants the owner
never sees.

Verified end to end against the live server
(~/phaseD/acceptance.mjs, all checks pass): a fresh
workspace with the Northpeak fixture — the routine
created before the call, the call ended, and with
nobody pressing Run now the driver fired the routine,
the gate answered yes with its basis, the plan read
the transcript and applied the outcome, and the deal
sat in Negotiation on the board. A second call with
a stranger was skipped at the gate and moved nothing.

## 262. Phase D pass 3: pipeline boards — deals and people (2026-12-16)

The board the tutorial works on now exists for both
kinds of pipeline. A CrmPipeline records what it
tracks ("opportunities" by default — every earlier
pipeline reads as one — or "contacts"); creating one
in the CRM pane's Pipelines form takes a Track choice
alongside the name and stages, and the list shows
"Deals ·" / "People ·" before the stage chain.

Opportunities gained a Board/Table toggle. The board
is the existing Kanban component fed by a synthetic
group field whose options are the selected pipeline's
stages (value = stage id, label = label), so a drop
calls the move route with the real stage id and the
domain records the stage history — the same write the
call-outcome routine makes. A pipeline selector sits
over the board; the table keeps its own filter.

Contacts gained stages. The Contacts object now
carries a Stage select (Lead / Subscriber / Customer)
from setup, and ensure_crm adds the field to
workspaces set up before it existed (on the
admin/owner ensure pass). A contacts pipeline's board
groups people by that field with the pipeline's own
stage labels, and a drop writes the cell through the
generic row-cells route. Creating a contacts pipeline
from the form runs the setup ensure first, so the
field is there when the board opens. Companies keep
their built-in stage board; the create flow offers
the two tracks that map to real pipeline objects,
and that mapping is the recorded limit.

Verified in the live UI (~/capture-runner/
board-verify.mjs, all checks pass): a deal dragged
Discovery → Negotiation on the board and the server's
board agreeing; a contact dragged Lead → Customer on
the people board and the cell read back as Customer;
a pipeline created through the form; zero page
errors. Bundle 942 KB gz.

## 263. Phase D pass 4: the record page serves every CRM kind (2026-12-16)

The record page the tutorial lives on — one company,
its enriched summary, its people and deals, and tabs
for its mail, files, tasks and calls — now exists,
and it serves contacts and opportunities as well as
companies (before this pass the panel rendered
companies only; the People and Opportunities tables
did not even wire row-open, which this pass also
fixes).

A Summary section heads the page, composed
deterministically from the record's own data: title
and stage, counts of people and opportunities, the
domain, the contact's company and emails, the deal's
pipeline, stage and value, and the last activity from
the timeline. There is no external firmographic
source behind it; the enrichment queue remains the
path for outside data, and the summary recomposes
from whatever the record holds.

Discussion is open on records. The discussion store
already served tasks and projects; its owner guard
now also accepts a database record in the caller's
workspace, and records gained comment routes beside
the CRM timeline route. Discussions are flat — the
tutorial's channel threading has no counterpart in
the store, and that is the recorded limit.

The remaining tabs ride existing machinery rather
than new stores. Emails lists the record's MailThread
associations, which mail ingest already creates when
a thread matches a contact or its company. Files
links ride the same associations store (kind "file",
source "manual"), so a linked file also appears in
the record's timeline; linking checks both records
live in the caller's workspace. Tasks filed from the
record carry its origin — the task create route now
accepts an origin item and stamps it as a manual
origin link, and TaskView exposes it. Calls lists
the workspace's calls whose participants match the
record or its linked records by name; the list
endpoint answers with per-call summaries read through
the scope-gated record path, so one inaccessible call
cannot fail the whole list.

Verified in the live UI (~/capture-runner/
record-verify.mjs, all 20 checks pass): the company,
contact and opportunity pages render their summaries;
a discussion comment posts and persists; a task filed
from the record carries the record's origin; a file
attaches and the link reads back; the Calls tab lists
a call the company joined; zero page errors. Bundle
964 KB gz.

## 264. Phase D pass 5: @-mention questions in agent chat (2026-12-16)

The tutorial's other signature moment — "@Northpeak
what's the status of this deal and what should I do
next?", answered from the record's full history with
the tool calls visible — now exists in the Agents
pane. The Start-a-session form gained a "Mention a
record" picker over the workspace's companies and
contacts. Choosing one composes the invocation: the
member's question as prose, then three planned reads
— crm.record, crm.timeline, crm.discussion — so the
session transcript shows the question, the calls, and
the gathered facts as the answer. Prose synthesis of
those facts into a recommendation is the live-model
wire (Phase E); the simulated runner's answer is the
witnessed reads themselves, labelled as such by the
runner's standing "simulated" mark.

The three reads are new protocol methods, all
read-only on the CRM surface. crm.record renders one
record readably: kind, title, and every live field as
text with relations resolved to the linked records'
titles. crm.discussion returns the record's
discussion comments as plain text.

crm.timeline deliberately does not reuse the
member-facing crm_timeline. That function hides what
the viewer cannot open (wp17's test stands, as does
wp21's pair: total attribution to the agent, and an
agent never inherits its invoker's private access —
an early draft of this pass defaulted invoked
sessions to delegate mode and both tests failed it;
the default stays None, with machines and routines
setting their own holders). The protocol read uses
crm_record_history instead: the same entries, bounded
by the caller's workspace and the credential's CRM
scope rather than the reader's per-item access, so
an agent asked about a record reports its history
whole — and the transcript witnesses exactly what
was read. Opening a target still goes through the
target's own surface and its access rules.

Verified in the live UI (~/capture-runner/
agent-verify.mjs, all 9 checks pass): the picker
offers the seeded company and contact; the session
for "what's the status of this deal and what should
I do next?" shows all three calls, and the results
carry the company's domain, a discussion note posted
to the record, and the file linked to it; zero page
errors.

## 265. Phase D templates pass (2026-12-16)

The routines form and the record page gained the two
template behaviours. The routines create form now sends
the routine's "only run if" condition (the field existed
in the domain since ledger 258; the form had no input
for it) and offers the event trigger as a picker over
the three event kinds the domain emits (call ended,
mail received, task created) with the free-text field
kept for custom kinds. A Templates row prefills the
whole form with the "Move deals after calls" routine
(the acceptance configuration verbatim). A template is
a prefill, not a new routine kind: what is stored is an
ordinary routine, editable before and after creation.

The Wrong Guess is a record action, not a routine (the
loop it comes from is a human habit, not a schedule).
On a company or contact record's Discussion tab it
drafts the deliberately-wrong-cause email through
Mail's existing draft flow — the draft waits for the
owner's approval and is never auto-sent — and records
a marker comment on the record ("Wrong guess sent —").
The count of markers is the state: causes rotate by
count from a fixed list of four, the weekly cap reads
the newest marker's timestamp (at most one guess per
record per week), and at three or more markers the tab
offers "Propose fix task", filing a task against the
record. The recipient is the contact's own first email,
or for a company its first person's. Corrections are
expected back as replies and land on the record as
discussion comments, where the count of guesses and
the corrections sit side by side.

Verification found a real defect class in the record
page, fixed in the same pass: the UI's record values
are the unwrapped cell values (the row conversion
strips the tagged wrapper), and three extractions
written against the wrapped shape silently found
nothing — the contact summary's email line, the
opportunity summary's value line, and the Wrong Guess
recipient lookup. All three now read the unwrapped
shape, and the contact summary shows its email.

Verified live: the template fills name, trigger,
condition and plan; the created routine stores the
event trigger and the condition verbatim; a wrong
guess produces the Mail draft, the marker comment and
count, and the engaged weekly cap; the record
verification suite still passes in full.

## 266. Phase D remainder: import dialog, dashboards, settings shell (2026-12-16)

The three items that kept their original order after
the parity build are done.

The Imports surface is now the dialog the audit asked
for, over the staged API that already existed: paste
CSV or pick a file, choose a target (any workspace
object, Tasks, or Documents), map each source field to
a target field or ignore it — the domain's rule that
every source field's fate is decided before staging is
surfaced as the mapping UI itself, with name-matching
prefilled — then stage, read the preview counts by
class, execute, and see the batch outcome, with the
failure report and undo one click away. The paste-JSON
form is retired. Verified end to end: two companies in
by CSV, both present server-side, undo removes them.

Dashboards is a new surface: a widget grid (count of
records, count by field, sum of a field) computed live
from the object's rows in the browser. Widget
definitions live in the browser's local storage —
there is no dashboard store in the domain yet, and the
pane says so; the numbers are always current because
they are computed from the rows on every render, but a
dashboard does not follow the member to another
browser until a store exists.

The Settings shell composes what administration the
build actually has: Profile (account, role, appearance
preference — written to the same store the shell reads;
it applies on reload because the shell owns the live
theme signal), Workspace (name and id; renaming has no
route and the shell does not pretend otherwise),
Members & roles, Integrations (the provider
connections Mail and Calendar used to improvise, with
connect/disconnect), API keys & developers (agent
credentials, with revoke), and Plans. Members needed
transport, not domain work: listing with resolved
emails, invitations, and removal were domain-complete
and are now exposed (GET /api/members, POST
/api/members/invite, POST /api/members/{id}/remove)
under the domain's existing authority rules — an Admin
may remove Members, removing an Admin or the Owner is
Owner-only, and the last Owner can never be removed.

Verified live: the settings surface renders every
section from real data, an invitation created in the
UI is stored server-side as Pending, and the members
API lists the owner with their email.

## 267. Workflows surface: routines seen as processes (2026-12-16)

Item 29 asked for the workflow and step views "the
backend supports", scoped honestly. The backend
supports exactly one workflow engine: routines — a
trigger, an optional gate, a plan — whose runs execute
as agent sessions, and a run's steps are its session
transcript. There is no second workflow store, and
this surface does not invent one.

The Workflows surface shows every routine as a
workflow card — trigger in plain words ("Every 60
min", "On call.ended"), the "only run if" gate, run
count, last run state and summary, consecutive
failures, with Run now and Enable/Disable — and one
merged feed of every run across all workflows, newest
first. A run with a session expands in place to its
steps: the transcript entries, gate verdict first,
exactly as the witness layer recorded them.

No canvas. A node drawing earns its place when a
workflow's shape explains something its run history
does not; no workflow in the system is there yet, and
the pane says the surface is list-and-runs on purpose.
Creation and editing stay on the Routines surface —
Workflows is the operational view, not a second
editor.

Verified live: a scheduled routine and its completed
run render on the card and in the feed, and the run's
steps expand to the real transcript.

## 268. Phase E opens: sharing routes and UI (item 33, 2026-12-16)

The grant machinery from the sharing pass — direct
grants, public links, the authority rules — existed
for a year of build time with no way to reach it: no
routes, no UI, and no way for an invited person to
accept an invitation either, so there was nobody to
grant anything to. Item 33 closes that.

Routes: GET /api/invitations/mine and POST
/api/invitations/{id}/accept (token-only, the domain's
accept flow with its addressed-account check intact);
GET /api/items/{id}/shares; POST /api/items/{id}/grants
and /public-links; POST /api/grants/{id}/revoke and
/api/public-links/{id}/revoke and /regenerate; GET
/api/public/{token} resolving a link with no account
to the item's id, title, and type. Grant creation
keeps every domain rule: grantor needs Editor standing
on the item, no granting above your own level, Owner
grants only from the item's owner, grantee must be a
workspace member. Listing an item's shares requires
some standing on the item. Public-link tokens are
returned exactly once — at creation, and at
regeneration, which returns the token alone (the link
row itself is unchanged) — because only the hash is
stored; regeneration and revocation kill the old token
immediately.

The document view gains a Share panel: member and
level pickers over the workspace's real member list,
the item's grants with revoke, and the public-link
controls with the one-time token shown in place. The
documents header comment that said sharing rides
workspace membership — true until this pass — is
updated to say the grant routes have arrived.

The public resolve returns metadata only (id, title,
type): rendering an item's content to anonymous
readers is a separate surface decision, not a side
effect of making links work.

Verified live with two accounts: invite, accept,
membership, grant at Editor, shares read-back, revoke;
then the link lifecycle — create, resolve without
auth, regenerate (old token 404s), revoke (token
404s) — and the panel rendering in the document view
with the member offered in its picker.

## 269. Phase E item 32: the IMAP/SMTP provider adapter (2026-12-16)

The port gets its first real adapter. App.provider is
now a dispatcher behind the WP14 ProviderPort: a
connection whose provider is "imap" routes to the new
adapter; everything else keeps the faithful simulated
provider, so demo connections and the acceptance suites
behave exactly as before.

The adapter is hand-rolled in the server crate, in the
house style (std networking, no protocol crates):
IMAP4rev1 — LOGIN, SELECT, UID SEARCH, UID FETCH with
literal handling — for reading, and SMTP — EHLO, AUTH
LOGIN, MAIL/RCPT/DATA — for submission, both over TLS
via rustls with the ring provider (the environment has
no system OpenSSL development libraries; the aws-lc-rs
default was deselected, and the dependency audit gained
the entry). A minimal RFC 822 reader does the rest:
header unfolding, RFC 2047 encoded-words, transfer
decoding, multipart text/plain preference, threading
by References then In-Reply-To then the message's own
id, direction by From, and RFC 2822 dates to millis.

Credentials never touch the database. A connection's
credential_ref names an environment prefix —
IMAP_<REF>_HOST/_PORT/_TLS/_USER/_PASS and the SMTP
companions — read from the server process environment
at sync or send time. Checkpoints are
"{uidvalidity}:{highest uid}"; a validity change
re-reads the folder and the domain's per-message
idempotency absorbs the duplicates.

Stated limits of this adapter: one folder per stream
(the stream's object id is the folder name), text
bodies only (attachments are not ingested — the
payload carries none), address lists split on commas,
calendar untouched (CalDAV is a different adapter),
and revoke is a local act because an app password has
nothing to revoke server-side.

Acceptance ran against a local server pair speaking
the real wire protocols (a minimal IMAP server with
two canned messages and an SMTP sink, both stdlib):
backfill ingested both messages as one thread with
subject, sender, body, date, and outbound direction on
the reply all parsed; an incremental sync added
nothing; a draft send arrived in the sink with the
right recipient, subject, body, and an
idempotency-derived Message-ID. What this does not
prove is a real external account — that step needs a
mailbox and its app password in the server environment
under a credential_ref, which is the owner's to place.

## 270. Phase E item 34: a real time-zone database (2026-12-17)

Fixed offsets are gone wherever a zone is what the
user means. A new tz module in the domain parses the
system zoneinfo database (TZif v1/v2, TZDIR honoured,
parsed zones cached) and answers offset-at-instant,
local-midnight, wall-clock rendering, and local-to-UTC
conversion with the gap and overlap rules stated in
its header: a nonexistent spring-forward time resolves
with the post-gap offset, an ambiguous fall-back time
to its first occurrence. The POSIX footer string is
not evaluated — instants beyond a file's last recorded
transition keep that offset; modern tzdata records
transitions decades out, and neither bookings nor
imports reach there.

Booking links carry a zone (an IANA name, defaulted to
"UTC" for links created before zones existed, which
reproduces their published behaviour exactly — the
window was previously defined as minutes from midnight
UTC). The window and the weekday are now read in the
link's zone: the caller names a calendar date, and the
host's day is that date in the host's zone. Unknown
zone names are refused at creation. Import plans
likewise accept a zone name beside the fixed offset;
when set, timezone-less datetimes convert through the
database (bare epoch values are instants already and
are never shifted), and a task due date's stored offset
is the zone's offset on that date.

Verified two ways. Unit tests against values
cross-checked with Python's zoneinfo on the same
tzdata: New York -300/-240 across DST, Cancun -300
year-round, Sydney +660/+600 inverted, local midnights
in New York and Sydney, the 2026 gap and overlap
instants. Live: a Cancun link's 9:00 window opens at
14:00 UTC; a New York link's opens at 14:00 UTC in
January and 13:00 in July — the hour moves with the
season, as it should — and an import straddling
spring-forward lands 09:00 at 14:00 UTC before the
transition and 13:00 UTC after it.

## 271. Phase E item 33: the CalDAV calendar adapter (2026-12-17)

The calendar sibling of ledger 269's mail adapter,
behind the same port and dispatcher (provider name
"caldav"), hand-rolled over the same TLS transport:
PROPFIND Depth:1 for etags, GET for changed resources,
a minimal HTTP client with Basic auth and chunked
decoding. iCalendar parsing handles line unfolding,
TZID times (resolved through ledger 270's tz database —
a New York 09:00 lands at 13:00 UTC in July), UTC and
all-day forms, TRANSPARENT as free, PARTSTAT responses,
and STATUS:CANCELLED.

The checkpoint is the resource map itself — href to
{etag, last payloads} — so a resource that vanishes
re-emits its last known event as a cancellation with
its fields intact, rather than blanking it on the way
out. Credentials follow the mail rule: credential_ref
names CALDAV_<REF>_URL/_USER/_PASS/_TLS in the server
environment. Submissions are refused with the reason
stated: no domain path submits on a calendar connection
in this build — bookings write domain events directly.

Stated limits: recurring events ingest as their master
record only (expansion is a separate decision, and the
domain has its own series machinery); floating times
(no zone, no Z) are read as UTC; one collection per
stream, the stream object being the collection path
under the base URL.

Accepted against a local file-driven CalDAV server
(etags are content hashes; editing or deleting a file
is a provider-side change): backfill of two events with
correct instants and free/busy, an etag change
re-ingested under its new title, a deletion landing as
a stored cancellation with the title intact, and a
second sync a clean no-op. As with mail, a real
external account is Shaw's credential step — the
adapter is live in the shipped server, waiting on a
credential_ref that names a real collection.

## 272. Phase E item 35: the runner port and the fleet-seat adapter (2026-12-17)

Shaw's call, made the same day the question was put to
him as a brief: do not choose between a fleet seat and
a model endpoint permanently — build the port, fleet
adapter first, endpoint later behind the same port when
Intendant must stand alone.

Plan derivation now sits behind a RunnerPort in the
domain, the way provider sync sits behind the
ProviderPort. A runner receives the instruction and
the method vocabulary (the protocol table restated) —
no credentials, no invoker identity — and returns the
session's fixed plan. Execution does not move: the
domain runs whatever plan comes back through the same
scope intersection and approval gates, and the session
records which runner derived it. The built-in
simulated runner (the DO-line templates) is the port's
first implementation and stays as the default and the
test double. The port governs the session entry points
— the invoke route and routines (the driver threads it
through). Two derivations stay in-domain by design:
nested agent.invoke (its instruction is authored by an
executing plan, and the fixed-plan invariant forbids
re-targeting from content) and machine sessions (the
paired agent's own bridge speaks the plan language
already).

The fleet adapter speaks one round trip: POST /plan
with the instruction, workspace, and vocabulary; the
seat answers a plan array, plan_text (parsed by the
same templates), or an error. Endpoint and optional
bearer token come from the server environment
(FLEET_RUNNER_URL/_TOKEN); INTENDANT_RUNNER=fleet
selects it, and selecting it without its endpoint is a
startup error — never a silent fall-back to simulation.
A seat that declines or cannot be reached fails the
invocation with the reason and creates no session; a
routine whose runner cannot derive records a failed
run with finish_run's failure bookkeeping, so a
failing seat disables a routine on the same terms as
any other failure instead of retrying forever.

Accepted against a local reference seat: the seat
received the instruction and the vocabulary, its read
executed and landed in the transcript, its gated
mail.send parked in AwaitingApproval under the same
gate a simulated plan faces, the session is stamped
runner "fleet", and a declining seat surfaced as a
runner error with no session created. The reference
seat proves the protocol and the witness path; a real
OrchestraOS seat bridge on the fleet side is the
follow-on, and until one is configured the live
deployment runs the simulated runner exactly as
before.

273. UI quality pass (Shaw's directive, 2026-12-19: not just functionality — the interface must look as great as the reference product it is graded against, then better; components absolutely modern). Method: a full rendered audit of the live app (49 captures across both themes plus populated CRM / tasks / calendar states), graded A–F per surface against the reference captures and a modern bar; the audit record itself is held outside this repository. Token layer first, because the defects were systemic: light --color-text-tertiary #969ca5 → #676d75 (contrast 2.76:1 → 5.22:1 on the base surface, 4.32:1 even on the rail — it failed WCAG AA everywhere it carried meaning) and dark #6d7278 → #8f959e (3.66:1 → 5.88:1); motion curves became tokens (--ease-out cubic-bezier(0.22, 1, 0.36, 1), --ease-in-out, --ease-in, --motion-slow 320ms) along with leading tokens — the UI previously contained zero cubic-bezier curves and zero @keyframes, every transition on the browser default ease. Entrance motion added: scrims fade, modal and menu cards fade + rise + settle on --ease-out, the slide-over slides from the right, all disabled under prefers-reduced-motion; buttons gained a 1px press state; rail tooltips now wait 400ms on hover instead of painting over the sidebar during pointer transit. Two broken token references fixed (the sign-in workspace hover and the command-menu input pointed at a nonexistent --color-accent, and the input at a nonexistent --text-md — the menu's heavy dark focus underline was the visible symptom; it now underlines in the accent). Calendar grids rebuilt: week and month were floating tiles (every day its own bordered rounded box); both are now continuous hairline grids inside one rounded frame, month gained the weekday header row and a filled today disc (month view previously never marked today), week today carries the accent wash. Controls: native file inputs restyled as dashed dropzones with a product selector button (Files and Imports — the last raw browser chrome on a product surface); selects lost the native chevron for a token-coloured one; the Tasks view switcher now marks the current view (it never did); the Routines create button is primary (it carried no class and rendered as a secondary); bare empty lines on Agents / Personas / Sessions / Approvals / Workflows moved onto the composed .pane-empty treatment, which itself changed from a solid grey slab to a dashed outline so an empty state reads as a place content will land. Grades moved (before → after): Files D → B−, Imports C → B−, Calendar month C− → B−, Calendar week C → B−, Tasks C → B−, Sign-in C+ → B−, Agents C− → C+, Routines C− → C+, Workflows D → C+, Approvals C− → C, Settings D+ → C+ (legibility only; its structure is unchanged), Inbox C+ → B−. Deliberately NOT in this pass, flagged as follow-on markup builds rather than CSS work: the calendar hour grid, the Settings structure, the Export plan table, sidebars for the six surfaces that render without one, the Inbox tab-row cleanup, and the stale CRM sidebar line after setup (a functional defect, recorded here, not a styling one). Gates: scripts/check.sh all green (fmt, clippy -D warnings, workspace tests, deps, licences, names, api-types); trunk release build clean. Bundle: wasm 1,079,651 → 1,082,064 B gz (+2,413 B); whole dist 1,106,289 → 1,111,470 B gz (+0.47%) — CSS +10.4 KB raw accounts for most of it; Phase F still owns reduction. Deployed to ~/intendant-live/ui-dist (previous dist preserved as ui-dist.prevUIQ273); the running server serves the dist from disk so no restart was needed; /api/health ok and the new asset hashes are served. Verification: before/after captures on the box at ~/intendant-audit/uiq-before, uiq-before-pop, uiq-after, uiq-after-pop, and frame-stepped motion captures at uiq-motion-after (mid-flight translucency on the first frame after the trigger, settled frames byte-identical from 40ms on — no jitter). The populated states live in a throwaway audit workspace (uiq-audit@example.com) created for this pass; sweeping it is a follow-on, as with earlier verification accounts.

274. UI composition pass (pass 2; Shaw's directive 2026-12-20, restated 2026-12-26: build the shell against the corrected IA — 19 rail sections to 14 — and the reference bar of the Noori dashboard set: look AND feel modern, graded on populated states in motion, after entry 273's grades were found overstated against its own captures). Shell: the rail now carries exactly the 14 IA sections in IA order (Home, Inbox, Approvals, Agents, Automations, Tasks, Messages, Mail, Calendar, CRM, Databases, Documents, Files, Settings); Search leaves the rail (command menu only, still reachable from the rail foot); Imports and Export stop being surfaces — Import launches from the Databases and CRM sidebars, and Settings gains a Data page holding the export; Workflows folds into Automations as its Runs page; Dashboards fold into Home as pages beside the live floor. Every section's secondary sidebar carries the IA's pages for that section, and the shell rebuilds the sidebar when the page argument changes, not only when the surface changes. New pages that did not exist before: Approvals splits into Pending / Standing approvals / History — Standing gathers grants from their current homes (per agent, per routine) with revoke, because the domain has no decided-approvals list History is read back from session transcripts, where each decision was witnessed paired with its request; Settings is seven real pages (Profile, Workspace, Members & roles, Integrations, API keys & developers, Plans, Data), each section shown only on its page. The plan tiers with Assign and the current-entitlement line moved out of the export pane into a dedicated EntitlementsPane on the Plans page — the first Data-page capture showed them riding along inside the embedded export pane, plan administration on the wrong page; the Data page now holds the export alone. Component system, applied as a system: one KPI anatomy (muted label, display numeral, tiny chip, faint dotted texture in the card corner) — the live floor gains a KPI row computed from its own signals (Needs you with the oldest wait, Working now with the parked-at-a-gate count, Just finished with a green +N-this-week chip, Standing work), and dashboard widgets take the same anatomy (count and sum widgets render the numeral with a "records" sublabel; group widgets render benchmark bars — solid at or above the group average, diagonally hatched below it, a dashed benchmark marker and an "avg" pill callout); sidebar rows gain small colour icon tiles (one soft hue per glyph family) and census counts render as plain right-aligned muted text rather than bubbles, the selected row a filled pill; panes mount with a short fade-and-rise on the existing motion tokens, disabled under prefers-reduced-motion. Defects fixed in passing, both proven in populated captures: (a) the Files upload control — entry 273 restyled the native input and its own after capture still showed "Choose File / No file chosen"; the input is now visually hidden inside a real dropzone label ("Upload a file" plus a hint line), and the Imports source input received the same treatment; the populated after capture shows no native control anywhere. (b) the CRM sidebar kept saying "not set up yet" after setup completed; setup success now navigates to the Companies page, which rebuilds the sidebar — proven with a fresh account: before setup the sidebar reads "CRM is not set up yet", after clicking Set up CRM in the pane it lists Records (Companies, People, Opportunities, Enrichment queue) and Pipelines without leaving the surface. Two further defects found BY the populated captures and fixed within the pass: the floor zones overflowed their surface horizontally (witness rows are buttons, which sized to max-content; rows now take the zone width, left-align, and ellipsize — measured after the fix: zones scrollWidth equals clientWidth and every row's right edge sits inside its zone, in both themes), and the Approvals/Settings defects above. Verification discipline, changed after 273: a seeded workspace (Pass 2 Studio — companies, contacts, a three-stage pipeline with deals in stages, a project with tasks in mixed states, files, a mail connection with a draft, calendar events, a persona and agent with completed and gate-parked sessions, a routine with a completed run, documents) was photographed across 40 after states with zero page errors, and every capture was read before grading; the first after run silently photographed the same state 39 times because the capture script scoped its sidebar clicks to a class the shell does not use (.cmp-pane-sidebar; the container is .cmp-shell-sidebar) — found by duplicate-hash comparison, fixed, and the run repeated, which is recorded here because a pass that grades its own harness's failures as the product's was exactly 273's failure mode. Motion: frame-stepped sequences (0/60/120/240/420ms) of shell navigation, the command menu opening, and the CRM record slide-over; the slide-over is fully open and composed at 240ms, navigation answers instantly in rail and pane head with the body following its data. Grades (before → after, populated): Home C+ → A− (KPI row, zones composed; the approval card still shows the domain's one-hour expiry — the no-expiry card model Shaw decided 2026-12-19 is domain work, still owed, and is named here rather than styled over), Files D → A− (defect (a) gone, dropzone composed), Settings D+ → B+ (real pages, correct content per page), Approvals C− → B+ (three pages, standing gathered with revoke), CRM C → B+ (sidebar truthful after setup, counts in the sidebar, record slide-over composed), Calendar C− → B (connected calendar shown once, seeded events on the week grid; the hour grid remains a markup build, still open from 273), Inbox C+ → B (the duplicated in-pane tab row is gone; the views live in the sidebar with a description line and a real Refresh — the seed produced no inbox entries, so its populated grade rests on the shell and empty states, the one surface where that caveat applies), Automations/Workflows D → B (one section, Runs as a page), Databases C → B (Import as a footer action), Messages/Mail/Tasks/Documents B− range, held back by pre-existing pane internals this pass did not rebuild. Remaining below the bar, named plainly: the calendar hour grid; mail's populated thread list (the simulated provider produces no threads — a provider limit, not a layout one); dashboard group widgets group a single bar when the grouped field is empty on most rows. Gates: scripts/check.sh all green on both the Nix and rustup toolchains (fmt, clippy -D warnings, workspace tests, deps, licences, names, api-types), exit codes captured directly; trunk release build clean. Bundle: wasm gzip 1,082,064 → 1,099,580 B (+1.6%; the new pages and the KPI system), Phase F still owns reduction. Deployed to ~/intendant-live/ui-dist (previous dists preserved as ui-dist.prevPass2 and ui-dist.prevPass2fix); no server restart needed; /api/health ok. Captures: ~/intendant-audit/pass2-before and pass2-after on the box, mirrored in the audit workspace outside this repository. The verification workspaces (uiq-audit@example.com from entry 273, pass2-seed@example.com, pass2-fresh@example.com) are swept in this entry's landing, restoring the 4-user / 4-workspace baseline, records backed up first (records_backup_pass2_20261226).

275. Home floor spacing fix (Shaw's eye-call on the pass 2 captures, 2026-12-26: "Too much space above each of the 'needs you', 'working now' and 'just finished' sections"). Measured on the rendered page before touching anything: from the KPI row's bottom edge to each zone's header text was 52px — the KPI row's space-4 margin-bottom (16px), then the zone's own space-3 top padding (12px), then the generic .surface h3 margin-top (space-6, 24px) stacking inside the zone box, because the only first-child exemption covered h3s that are direct children of the surface, not headings inside a section. Fix, floor-scoped in components.css: .wit-zone > h3 loses its top margin, and .wit .kpi-row margin-bottom tightens from space-4 to space-3 (.kpi-row is used only by the floor). The whole stack above every zone header now breathes at the zone's own 12px rhythm: measured after, both themes — KPI bottom to zones top 16px → 12px, zone top to header text 36px → 12px, total 52px → 24px; header-to-first-card unchanged at 12px. On the trailing grey expanse inside "Just finished": measured, it is the zone's uniform 12px bottom padding, identical in every zone — the zones grid uses align-items: start, so there is no height equalization to remove; the expanse in the capture is the page background beside the tall Needs you zone, structural, left as is. Nothing else changed: zone structure, horizontal layout, and all content identical — spacing only. Verification: the pass 2 seed workspace was re-created (pass2-seed@example.com), Home captured light and dark before and after at 1440x900 and read before grading; zero page errors; the surface reports scrollWidth equal to clientWidth in both themes (no horizontal overflow). Gates: CSS-only change — trunk release build clean; no Rust changed, so no check.sh run was needed. Deployed to ~/intendant-live/ui-dist (previous dist preserved as ui-dist.prevSpacing275); no server restart needed; /api/health ok and the new components stylesheet hash is the one served. The seed workspace is swept in this entry's landing, restoring the 4-user / 4-workspace baseline, records backed up first (records_backup_spacing275_20261226). Captures mirrored in the audit workspace outside this repository (pass2/home-spacing-fix).

276. Tabular numbers + one title line (Shaw's two design rules, stated 2026-12-27 as global rules, not surface fixes: "Tabular numbers. All item titles must have their left most character on the same vertical line"). Rule 1 — tabular figures: tokens.css gains `font-variant-numeric: tabular-nums` on :root. The property inherits through the whole tree; the only font shorthand anywhere in the stylesheets is `font: inherit`, which carries the inherited value, and no component sets font-variant-numeric, so one declaration covers KPI numerals and delta chips, sidebar census counts, table cells and row numbers, file sizes, dates and times in lists, amounts and percentages. Font check, done before relying on it: the product stack is --font-ui (system-ui, -apple-system, "Segoe UI", Roboto, "Helvetica Neue", sans-serif) and every face it resolves to — SF Pro, Segoe UI, Roboto, and the Linux sans faces — ships a true tabular-figure feature, so the declaration asks each font for its real tabular figures; the KPI numeral renders in --font-ui (inherited from .kpi-card), and the Georgia display-serif token is defined but used by no component. Verified on the rendered app with an in-shell probe: computed font-variant-numeric went from "normal" to "tabular-nums" on shell text, the KPI numeral, a sidebar label, and a table numeral. One honest limit on the width evidence: on the capture box's Linux Chromium the resolved sans face already has fixed-width digits (10×"1", 10×"8", and "0123456789" all measure 101.8px before and after), so digit-width equality there cannot discriminate; the computed-style change is the operative proof on this box, and on the platforms where the default figures are proportional (SF Pro, Segoe UI) this rule is precisely what makes the columns align. Rule 2 — one title line: every list surface was audited in source and then measured on the rendered page (Range rect over each title's first text node, per list). Four real violations, one root cause under three of them: the generic pane-button rule (.surface button:not([class*="cmp-"]), specificity 0-2-1) silently outranked the row classes (0-1-0), so its justify-content: center centred row content as a group — title x wandered with title length — and its align-items: center centred mail thread subjects. Fixes, all in a marked pass-276 section of components.css plus two small markup changes: (a) .surface button.msg-channel-row reasserts justify-content: space-between and .surface button.mail-thread-row reasserts align-items/justify-content: flex-start, at winning specificity; (b) Files rows stop reusing the channel row and become a dedicated .file-row (panes.rs) with a fixed 28px type-icon slot (.file-tile, document glyph) and left-aligned titles — the task's named mechanism for the surface whose rows were centred cards; (c) sidebar rows reserve the tile slot even when an item carries no icon (.cmp-side-row:not(:has(> .cmp-side-tile)) > .cmp-side-label takes a 22px + space-2 margin), and Tasks sidebar project items gain the folder tile every other sidebar item carries (app.rs), so the reservation is a guarantee rather than the visible treatment; (d) Messages Directory rows (.msg-dir-row, a div the button rule never reached) take the channel rows' horizontal padding, so their titles join the same column line. Measured before → after (first-character x spread per list, px): Tasks sidebar 30 → 0 (the icon-less project row sat exactly one tile + gap left of its siblings), Messages channels 27.7 → 0, Files rows 14.5 → 0 (light and dark; all three titles now at x=366), Documents list 1.1 → 0. Already on the line and re-measured at 0: Home sidebar, Tasks list, Agents rows and session rows, Databases table, Approvals card (single gate-parked card in the seed). CRM tables, measured per table and per column: Companies and People title chips at x=356 in every row, Opportunities Name chips at 412 and Company relation chips at 1118.1 in every row (the two x values are two columns, each internally at spread 0; the Opportunities table's extra offset is its row-number column). Board cards: the seed puts one card in each pipeline column, titles at 350 / 630 / 910 — the 280px column pitch, each title on its own column's line. Audited clean in source, not measurable in the seed: Inbox entries and Mail threads (the seed produces no inbox entries and the simulated mail provider produces no threads — the same provider limits recorded in 274; both lists are uniform .entry / .mail-thread-row markup with the title first and no leading-slot variance), Approvals standing rows (.standing-main is always the first child), the create-modal rows (every row renders the same fixed-size icon), the command menu (text-only rows), and the Settings members list. Not a list and left alone: the sidebar foot's lone Sign out action row. Zero page errors across the after run; scrollWidth equals clientWidth (1139) on Home, Tasks, CRM, and Files. Gates: scripts/check.sh all green on the Nix toolchain (exit code captured directly), and the identical gate sequence (fmt, clippy -D warnings, workspace tests, deps, licences, names, api-types) all green on the rustup toolchain — run step-by-step rather than through the wrapper because check.sh prepends ~/bin (the Nix cargo) to PATH; trunk release build clean. Bundle: wasm gzip 1,099,580 → 1,101,194 B (+1,614 B; the file-row markup and tile), Phase F still owns reduction. Deployed to ~/intendant-live/ui-dist (previous dist preserved as ui-dist.prevAlign276); no server restart needed; /api/health ok and the new tokens/components stylesheet hashes are the ones served. Sweep: the verification workspace (pass2-seed@example.com, re-created for this pass) is removed and the 4-user / 4-workspace baseline restored — the adapted pass-2 sweep script stopped after its backup step because email_index and signin_codes are collections inside records in the current schema, not the tables the old script expected; the completed sweep keyed on the seed user key, workspace key, and email across all collections: 214 records backed up (records_backup_align276_20261227) then deleted, zero seed references remaining. Named remainder: the blob bytes of the three seed uploads (272 bytes total) were not deleted — blob ids are not referenced as strings in file records, so the seed's blobs cannot be identified without risking other workspaces' files, and no previous sweep has touched the blobs table. Captures: ~/intendant-audit/pass276-before and pass276-after on the box (with measurements.json in each), mirrored in the audit workspace outside this repository (pass276/).

277. Files tile bounds (Shaw's eye-call on the pass-276 Files capture, 2026-12-27: "Line alignment seems to be above and below the top and bottom of each file's icon. It should be within the bounds of the top and bottom borders of the div"). Measured before touching anything, on the rendered page: every Files row pairs the fixed 28px .file-tile with a two-line text block (.doc-row-main: title over meta) 41px tall, and because the row centres its items the text block poked exactly 6.5px above the tile's top border and 6.5px below its bottom border — every row, both themes. Fix, CSS-only in components.css: .file-tile trades its fixed height for min-height: 28px plus align-self: stretch, so the tile stretches to the row's content height and the whole text block sits within the tile's top and bottom borders; the glyph stays centred (the tile is inline-flex with centred content), and the tile's width is unchanged, so the pass-276 title line and the tabular-figures rule are untouched. Measured after, per row and in both themes: tile height 28px → 41px, tile top equal to text top and tile bottom equal to text bottom on all three rows — overflow 0px above, 0px below; title x unchanged at 366 on every row; zero page errors; scrollWidth equals clientWidth (1139). Audit of the same pattern — an icon tile or avatar beside a two-line text block — across the UI, in source and, where the seed reaches them, on the rendered page: Documents rows reuse .doc-row-main's two-line block but carry no tile, so there is nothing for the text to escape — clean; Agents rows (.wit-row + .wit-row-main, two and three lines) carry no tile or avatar — clean; Messages channel rows carry no tile and are single-line, and chat message rows (.msg-avatar, 32px) anchor a free-form message body in the standard chat pattern — the avatar bounds no text block — clean; Mail thread rows are a column layout with no tile — clean; sidebar rows (.cmp-side-tile, 22px) sit beside single-line labels — clean; the workspace switcher tile (24px) sits beside a single-line name — clean; CRM inline avatars ride single-line table cells and meta lines, and the record-header tile sits beside the single-line record name with its meta on a separate row below — clean; chips (.cmp-chip-tile) are single-line — clean; Inbox and Tasks rows use no tiles at all — clean. Files was the only instance of the defect. Gates: CSS-only change — trunk release build clean; no Rust changed, so no check.sh run was needed; the wasm is untouched. Deployed to ~/intendant-live/ui-dist (previous dist preserved as ui-dist.prevTile277); no server restart needed; /api/health ok and the new components stylesheet hash (ec178e7626ba80eb) is the one served. The verification workspace (pass2-seed@example.com, re-created for this pass) is swept in this entry's landing, restoring the 4-user / 4-workspace baseline: 177 records backed up (records_backup_tile277_20261227) then deleted, zero seed references remaining; the seed uploads' blob bytes carry the same named remainder as entries 274–276 (blob ids are not referenced as strings in file records, so they cannot be identified without risking other workspaces' files). Captures: ~/intendant-audit/pass277-before and pass277-after on the box (measurements.json in each), mirrored in the audit workspace outside this repository (pass277/).

278. Files square tile — correction of 277, whose approach Shaw rejected (2026-12-27: "that does NOT mean to make the fuckin div icon taller. Reduce the space between the lines just a bit and make the icon divs square"). Entry 277's stretched tile (28px wide, stretched to the 41px text block) is reverted: .file-tile loses align-self: stretch and its min-height behaviour. In its place, two moves, both CSS-only in components.css. (1) The file row's two-line text stack is tightened "just a bit", scoped to .file-row so Documents rows — which share .doc-row-main — are untouched (no shared-class change, so no Documents re-verification was owed): both lines drop from the surface line-height 1.5 to 1.25 and the stack gap from 2px to 1px, taking the block from 41px to 33.5px measured. (2) .file-tile becomes a true square, width == height == 34px — the tightened block's height rounded to the whole pixel — with the glyph centred; the block sits within the tile's top and bottom borders (centred on the row axis, a quarter-pixel of slack each side). Measured on the rendered page, per row and in both themes: tile 28x41px (width x height) -> 34x34px; text block 41px -> 33.5px; text overflow 0px above and 0px below on all three rows; title x moves 366 -> 372 on every row (the slot widened by the square's extra 6px, the gap unchanged) and stays uniform, so the pass-276 title line holds; zero page errors; scrollWidth equals clientWidth (1139). Gates: CSS-only change — trunk release build clean; no Rust changed, so no check.sh run was needed; the wasm is untouched (same hash as 277). Deployed to ~/intendant-live/ui-dist (previous dist preserved as ui-dist.prevSquare278); no server restart needed; /api/health ok and the new components stylesheet hash (d68ace7539aef13e) is the one served. The verification workspace (pass2-seed@example.com, re-created for this pass) is swept in this entry's landing, restoring the 4-user / 4-workspace baseline: 177 records backed up (records_backup_square278_20261227) then deleted, zero seed references remaining; the seed uploads' blob bytes carry the same named remainder as entries 274–277 (blob ids are not referenced as strings in file records, so they cannot be identified without risking other workspaces' files). Captures: ~/intendant-audit/pass278-before and pass278-after on the box (measurements.json in each), mirrored in the audit workspace outside this repository (pass278/).
