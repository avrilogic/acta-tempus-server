# ActaTempus Constitution

ActaTempus records working time for freelancers and small teams: time entries
per project, a timer that follows the user across devices, attendance, reports,
documents and organisations with roles. One program in Rust (axum, Connect-RPC,
sqlx) with the static SvelteKit 3 app inside; it runs as several stateless
replicas on PostgreSQL, or as a single process with SQLite in a file.
These principles come from what running the app taught; `CLAUDE.md` and
`docu/` hold the details.

## Core Principles

### I. Replicas are stateless

Nothing that must survive lives in process memory or on a pod's disk: data in
PostgreSQL, files through `storage` (`fs` on a shared volume or `s3`). What may
be lost goes through PostgreSQL too: counters in an unlogged table, change
events over `LISTEN`/`NOTIFY`. Work that must run once (seed, migrations,
holiday sync) claims a lock or a slot in the database. Settings come from `config`
only. `TZ` is identical on every pod.

Several replicas need PostgreSQL. A single process may keep its data in SQLite
instead; there the one writer takes the place of the locks between replicas and
events stay inside the process. Everything else holds for both, and only the port
`platform/src/db/` knows which of them it is.

Rationale: The app runs as at least two pods behind round-robin; anything kept
in one process is wrong on the other. On one computer there is no other, and a
server to look after would keep people from using the app there.

### II. Access is decided on the server

Every write checks the user's ability for the organisation it touches
(`can()` with an `orgId`), and every ID from the client is scoped to that
organisation before it is used. Every call of the contract has its line in the
access table (`crates/server/src/access.rs`); a call without one is refused.
What the web app hides is convenience, not protection. Passwords never leave
the server.

Rationale: Hiding a page does not stop a request.

### III. Bookings are never lost

A time entry is a record of paid or billable work. Deleting a project,
customer, user or organisation never cascades into `time_entries`; deletions
go through `deletion.rs`. A change to an entry keeps it whole: moving it to
another day, changing its start or its duration, or stopping a timer yields a
valid entry or an error, never half of one. Migrations work with the previous
release's code (expand, then contract).

Rationale: A user who loses an hour of booked time stops trusting every other
hour in the app.

### IV. Time is unambiguous

Durations are seconds (`duration_sec`), instants are epoch milliseconds in
`bigint` columns and `Timestamp` in the contract, a day is local midnight in the
server's `TZ` in the tables and an ISO date in the contract.
The running timer is server state, its client view is derived from
`startedAt`; no device keeps its own clock of what was worked.

Rationale: Two devices with two clocks produce two different working days.

### V. Every user flow has a test that runs it

A change to a call keeps `webui/e2e/api.spec.ts` covering it; a new or changed
user flow (timer, entry dialog, calendar, attendance) gets a Playwright test
that drives the browser; a rule gets a test beside it. `npm run check` and
`npm run lint` in `webui/`, clippy and rustfmt in `backend/` are green before a
commit; the database tests of the crates run on PostgreSQL and on SQLite; the e2e suite runs against the built program on a fresh database and, for anything touching live updates or locks, against the
two-replica cluster (`make cluster`).

Rationale: The app is used daily; a regression in the timer costs real hours
before anyone notices.

### VI. German interface, English code

UI text is German and goes through `i18n.t()` (locales `de`, `en`); URLs,
identifiers, docs and specs are English. Svelte 5 runes throughout,
shadcn-svelte components instead of hand-made controls (never a native
`<select>`), new IDs from `new_id()`, list queries with an explicit `order by`.

Rationale: One language per layer keeps the code searchable and the UI
consistent.

### VII. The code keeps its borders

Rules without input or output live in `acta-rules` and get the time and the zone
as values. An area is a crate with its part of the contract; which area may use
which stands in `crates/server/tests/architecture.rs`, as do the tables with a
single write path (time entries, master data, sessions). Generated code is
checked in and never edited. No `unwrap` outside tests, no `unsafe`.

Rationale: History, marker and undo hang on the one write path; a second one
breaks them without anybody noticing.

## Development workflow

- New features are described with Spec Kit under `specs/NNN-name/` (skills
  `/speckit-*`), in this order: `spec.md` (what and why, no technology),
  `plan.md` (how, with a Constitution Check against this file), `tasks.md`
  (per user story, tests first). An open `[NEEDS CLARIFICATION]` blocks the
  next document; the owner's answers go under _Clarifications_ in the spec
  before code is written. What building teaches goes back into spec and plan.
- Numbers continue across both places: the features before Spec Kit live in
  `docu/feat/` (001–007 by date) and stay the reference for their area; the
  first feature under `specs/` is 008 (`create-new-feature.ps1 -Number 8`),
  after that Spec Kit counts on.
- Commit messages in English, Conventional Commits.

## Governance

This constitution takes precedence over habits and single plans. Every
`plan.md` has a Constitution Check that names each principle it touches and,
where it deviates, why. It is changed in a commit of its own with a new
version:

- MAJOR when a principle is dropped or reversed;
- MINOR when one is added or substantially widened;
- PATCH for wording.

Running guidance for agents lives in `CLAUDE.md`; it must not contradict this
file.

**Version**: 2.1.0 | **Ratified**: 2026-12-05 | **Last Amended**: 2026-12-26
