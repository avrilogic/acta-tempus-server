# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

ActaTempus is one Rust program: a Connect-RPC API (binary protobuf), `/mcp` for agents, files and exports, and the static SvelteKit 3 app built into it. PostgreSQL beside it, or SQLite in a file when no `DATABASE_URL` is named (one process, the Windows package); nothing else. No Node at runtime, no server-side rendering.

## Commands

```bash
make deps                    # PostgreSQL in Docker (:5433)
make run                     # migrate, then backend (:3000) and web app with hot reload (:5173)

# webui/
npm run check                # types and Svelte, warnings are errors
npm run lint                 # Prettier and oxlint; npm run format formats
npm test                     # vitest: pure rules (tests/rules/)
npm run gen                  # code from proto/ (buf); check it in, CI compares
npm run build:embed          # build the app and put it where the program embeds it
npm run test:e2e             # Playwright (e2e/) against the built program on acta_tempus_e2e
E2E_BROWSER_CHANNEL=chrome npm run test:e2e   # with the installed Chrome when Playwright's browser cannot be downloaded

# backend/
cargo run                    # serve; `cargo run -- migrate` only migrates
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p acta-<area>    # on SQLite; TEST_DATABASE_URL=postgres://acta:acta@localhost:5433 on PostgreSQL (`make deps`)
make cluster                 # 2 app containers behind a round-robin proxy on :3100
node scripts/deps.mjs audit  # known vulnerabilities (also `outdated`)
```

`npm run test:e2e` starts `backend/target/debug/acta-tempus`: build the app (`build:embed`) and the program (`cargo build`) first. A debug build reads the embedded files from disk, so after a change of the web app `build:embed` is enough. `E2E_BASE_URL` points the suite at a running deployment.

E2E specs: `api.spec.ts` calls every service, `mcp.spec.ts` the MCP service with every tool, `sessions`, `roles`, `permissions`, `account-lock`, `collaboration` the rights, the others one page or dialog each. `SEED.clock` (finn) records with the Stempeluhr, `SEED.member` (kai) from entries. `e2e/rpc.ts` turns plain names and objects (`api(request, 'timer.start', {…})`) into calls of the contract. Wait with `settled(page)`, never `networkidle`: the live stream stays open.

CI (`.gitea/workflows/`): `ci.yml` runs all of the above, `image.yml` builds the image on `main`, a tag `vX.Y.Z` makes a release (`docu/release.md`: `CHANGELOG.md` English and `CHANGELOG.de.md` German, both for every change; the version is only in `webui/package.json`), `audit.yml` looks for vulnerabilities. `windows.yml` builds the Windows package on the Linux runner (`scripts/windows-package.mjs`). `github.yml` offers a finished release on GitHub too, the same files (`scripts/github-release.mjs`). Deployment guides: `docu/deploy/docker.md` (Compose, `deploy/docker/`), `docu/deploy/k3s.md` (Helm chart `deploy/helm/acta-tempus`) and `docu/deploy/windows.md`.

## Architecture

**Stack:** Rust (axum, connectrpc with buffa, sqlx, jiff), PostgreSQL 17 or SQLite; Svelte 5 (runes, async), SvelteKit 3 with adapter-static, connect-web, Superforms with valibot, Tailwind CSS 4, shadcn-svelte.

**Runs as several stateless replicas** (`docu/feat/multi-node/`). Nothing that must survive may live in process memory or on the local disk: data in PostgreSQL, uploads via `storage` (`fs` or `s3`), counters in the unlogged table `rate_counters`, change events over `LISTEN`/`NOTIFY`. Settings only via `Config` (`platform/src/config.rs`). Several replicas need PostgreSQL; with SQLite one process has the file.

```
proto/acta/<area>/v1/   the contract
backend/crates/
  rules       pure rules: permissions, leave, working time, agents, master data, changelog
  platform    config, db/ (port to the database), migrations/, migrations-sqlite/, zone, errors, events, sessions, storage, notifications, ids
  accounts    sign-in, memberships, invites, organisations, people, administration, deletion
  entries     entry_store, history and undo, timer, live events, master data
  leave       holidays, leave, leave account
  worktime    attendance, recording modes and models, contracts, special days, reminders
  agents      API keys, agent reports, postgate
  mcp         /mcp and its tools
  files       documents, screenshots, logo, exports, a person's report
  signup      sign-up, onboarding, demo data
  server      wiring, access, HTTP, the embedded web app, schedulers, commands, backup, move-to, windows/ (double click, service)
webui/        the interface
```

Which crate may use which, and which file alone may write which table, is checked by `server/tests/architecture.rs`.

### Routes

German-language UI, **English URL paths** (`webui/src/routes/(app)`; `resolve()` takes the group along: `resolve('/(app)/time')`):

| Path                                                                     | Description                       |
| ------------------------------------------------------------------------ | --------------------------------- |
| `/login`, `/register`, `/join/[token]`, `/onboarding`                    | Sign-in, sign-up, invitations     |
| `/forgot-password`                                                       | New password with a code by mail  |
| `/enter/[slug]`                                                          | An organisation's own sign-in     |
| `/`                                                                      | Dashboard (today's entries)       |
| `/time`                                                                  | Weekly time grid                  |
| `/projects`, `/projects/[id]`, `/customers`                              | Master data                       |
| `/reports`                                                               | Auswertung                        |
| `/attendance`                                                            | Arbeitszeit (entries or clock)    |
| `/calendar`                                                              | Kalender: week, month, year, team |
| `/leave/certificate`                                                     | Urlaubsbescheinigung (print)      |
| `/documents`                                                             | Dokumente                         |
| `/profile`, `/profile/{notifications,organizations,api-keys}`            | My account (user menu)            |
| `/team`                                                                  | Org members                       |
| `/settings`, `/settings/{users,activities,worktime}`                     | Organisation (orgadmin)           |
| `/admin`, `/admin/{users,organizations,holidays,settings,agent-reports}` | Platform admin (superadmin)       |
| `/notifications`, `/changelog`                                           | Notifications, Was ist neu        |

With `SITE_HOSTS` the app is at `app.<host>`: `<host>` leads there, and `<slug>.<host>` to `/enter/<slug>` (`specs/020`).

What the program answers itself: `/acta.<area>.v1.<Service>/<Method>` (Connect), `/api/documents`, `/api/screenshots`, `/api/org/logo`, `/api/org/logo/<slug>` (for everybody), `/api/export/*`, `/api/reports` (bodies that are files), `/mcp`, `/healthz`, `/readyz`. Everything else is the web app; the German addresses of before redirect to the English ones (`server/src/webui.rs`).

### Auth & Roles

- `session_token` cookie (HttpOnly); the database holds only the token's SHA-256 (`platform/src/session.rs`). `accounts/src/auth.rs`: `create_session`, `set_password` (the only way to set the password of an existing account: ends the person's other sessions), throttling
- Rights of a call: one line in its area's access table (`Access`, joined in `server/src/http.rs`); a call without a line is refused, and a test says so. A method checks itself what depends on the record: scope every id to the actor's organisation
- Roles: one per organisation (`memberships`: `orgadmin`, `member`, `solo`) plus the platform flag `is_superadmin`; `can()` in `rules/src/permissions.rs`, its twin for what to show in `webui/src/lib/permissions.ts` (`docu/feat/multi-role/`)
- Several organisations per account: `users.org_id` is the **active** one. List people of an organisation via `memberships`, never `users.org_id` (`docu/feat/collaboration/`)
- Seats (`specs/023`): a number per organisation, by default the platform's `org_seats` (0 = unlimited). Whoever makes a member or an e-mail invitation asks `accounts/src/seats.rs` first. No prices and no payments in this program; `SEATS_URL` only links to a page elsewhere
- Codes by mail (`accounts/src/mail_codes.rs`, `platform/src/mail.rs`) confirm a sign-up and replace a forgotten password, only where `SMTP_HOST` is set
- Telling somebody something (`specs/027`, `docu/mail.md`): only `notify()` in `platform/src/notifications.rs`; it decides between the list, a mail at once and the mail of the day by what each recipient chose. Mails go only to an address with `users.email_confirmed_at`. What touches the security of an account goes through `tell_owner()`
- Providers (`specs/020`, `docu/providers.md`): `accounts/src/providers.rs` settings, `arrivals.rs` the way there and back. That of an organisation opens this organisation only: `Actor::only_org`, `Need::Account` for calls that touch the whole account; `Actor::closed_org` is an organisation that wants a visit to its provider first
- Locking an account (`specs/017`): `accounts/src/account_lock.rs`. Nothing is deleted or stopped, a running timer included
- Deleting one's own account (`specs/026`): `accounts/src/delete_account.rs`. Where an organisation keeps records of the person, the row stays closed (`users.closed_at`) with the name only; a new table with records of people in an organisation belongs into `has_records!` in `deletion.rs`

### Data flow in the web app

1. `lib/frame.ts` asks once who is signed in and for the master data, people and recent own entries; `routes/(app)/+layout.ts` sends the browser to `/login`, `/onboarding` or `/no-organization`
2. A page asks for what it shows in its `+page.ts`, or in the component with `latest(() => …)` or `browserQuery()` in a `<svelte:boundary>` (`lib/refresh.svelte.ts`)
3. Calls are made only in `lib/calls/<area>.ts`: they take and return the types of `lib/types.ts` (epoch ms, `Date`, German strings), nobody else touches generated messages. Clients come from `lib/api.ts`
4. After a change: `refreshAll()` from `lib/refresh.svelte.ts` (not the one of `$app/navigation`, which leaves the frame as it was)
5. Forms: `createForm(schema, initial, submit, …)` from `lib/form.ts`; the server's refusal lands at its field
6. Live updates: `LiveService/Events`, a server stream; after a write the backend calls `events.publish(user_id, kind)`. `connectLive()` in `lib/stopwatch.svelte.ts` opens it again when it ends and then loads the page's data

### Areas worth knowing

- **Time entries** (`specs/013`): `entries/src/entry_store.rs` is the only write path (person lock, `version`, `agent_via`, one `entry_changes` row per entry); `entry_history.rs` history and undo of operations
- **Timer** (`specs/008`, `specs/012`): server state in `active_timers`; stopping or switching writes one entry per run segment (`timer_booking.rs`), so pauses stay gaps. `TimerDialog` starts with a start time or edits the running timer; the header shows one clock, `TaskTimer` or `PresenceClock` (`lib/components/clock/`)
- **Master data** (`specs/015`): `entries/src/master_data.rs` is the only write path for customers, projects and activities (rules in `rules/src/masterdata.rs`, one `master_data_changes` row per change); `master_data_history.rs` history and undo of an agent's operation
- **Leave** (`specs/010`): leave is a range; pure rules (entitlement, day cost, balance) in `rules/src/leave/`, `leave_requests.rs` previews, records, changes, halves and withdraws, `leave_account.rs` carry-over, bookings, § 6, certificate
- **Working time** (`specs/012`): rules in `rules/src/worktime/` (working day from intervals with the ArbZG § 4 hints, recording mode, segments); a personal organisation has these settings in `/profile`, not `/settings/worktime`
- **Agents** (`specs/013`–`015`, `docu/agent-bridge.md`): keys in `agents/src/api_keys.rs`; a program that signs in through the browser (`specs/024`, OAuth) gets one of them: `agents/src/programs.rs`, `mcp/src/sign_in.rs`, page `/allow`; `mcp/src/` the service (gates in `handler.rs`, tools in `tools/`, one answer per `requestId`), `mcp/src/computer.rs` hands an agent's question on to ActaTempus Desktop (`specs/025`), pure rules in `rules/src/agent/`
- **Reports to the developers** (`specs/014`, `specs/016`): agents with `report_issue`, people with "Fehler melden"; `agents/src/agent_reports.rs` stores, `agent_reports_postgate.rs` sends to postgate and follows its feed (one pod, advisory lock). An agent's text is never rendered as markup
- **Dates and times** (`specs/011`): `lib/components/datetime/` with the parser in `lib/datetime-input/`; `bind:value` stays `YYYY-MM-DD` / `HH:MM`
- **Uploads**: only through `storage` (`platform/src/storage.rs`) with its keys

## Features (Spec Kit)

New features are described with Spec Kit under `specs/NNN-name/` (`spec.md` →
`plan.md` → `tasks.md`, skills `/speckit-*`), checked against
`.specify/memory/constitution.md`, overview in `specs/README.md`. Numbers
continue after `docu/feat/` (first: 008). An open `[NEEDS CLARIFICATION]`
blocks the next document; answers go under _Clarifications_ in the spec.
Specs before 018 name files of the TypeScript backend; its Rust counterpart has
the same name in snake_case. Known oddities taken over from it:
`specs/018-rust-backend/findings.md`.

## Conventions

- UI text in **German**, route URLs in **English**; code, comments, docs in English
- **i18n:** `lib/i18n`, `i18n.t('key')`, locales `de`/`en`; the person's locale > cookie > browser > `de`. Messages of the backend are the sentences people see, in the same language: a refusal carries both, `Text::new("de", "en")` or `text!(…)` (`rules/src/i18n.rs`), and `platform/src/language.rs` picks one where the answer leaves the server; `Text::same` only for codes and protocols
- Svelte 5 **runes** throughout; attachments (`{@attach}`), not actions; no `{#await}`
- Never a native `<select>`, always `ui/select`; dates and times never with the browser's `type="date"`, `"time"` or `"datetime-local"`. E2e tests `.fill()` date fields with ISO or German values and read the German display (`19.11.2026`)
- Password managers stay out of every field (`lib/no-fill.ts`): `Input` sets it, a raw text `<input>` spreads `{...noFill()}` last; only `autocomplete="username"` / `"current-password"` stay fillable
- Imports in `webui` go through `#lib/…` with the extension `.js`
- Contract: instants are `Timestamp`, days ISO strings, durations `…_sec`, closed sets enums with `UNSPECIFIED`; field names spelled out (`description`, `budget_hours`). A field number is never used again
- Time: durations as seconds, instants as epoch ms (`bigint`); a day is local midnight in `TZ`, converted only in `platform/src/zone.rs`. `TZ` must be identical on all pods
- An entry's `date` is the instant of its start; filter a day with a range, never by equality with midnight
- Working time comes from the recording mode of the day (person → model → organisation default → `entries`)
- SQL: bound parameters only, `db::query_as` with `FromRow` (never `sqlx::` outside `platform/src/db/`), list queries with an explicit `order by`; functions that take part in a transaction take `&mut Connection`
- One statement for both databases (specs/021, `docu/architecture.md#the-database`): PostgreSQL's words, without what SQLite lacks (`now()`, writing in `with`, `distinct on`, `lateral`, arrays as columns). `server/tests/statements.rs` shows what does not fit. Nothing in a transaction waits for a network
- Errors: `platform::Error` (`invalid`, `forbidden`, `not_found`, `conflict`, `fault`); a fault is logged and never shown. No `unwrap`/`expect` outside tests, no `unsafe`
- New row IDs via `new_id("prefix")` (`platform/src/ids.rs`)
- Migrations: a new file `platform/migrations/NNNN_name.sql` and its twin in `platform/migrations-sqlite/`; one in `main` never changes again and must work with the previous release's code (rolling updates: expand → contract). The tests need it as well: a row for a new table in `platform/src/db/transfer/rows.sql`, and in the test of `platform/src/db/postgres.rs` what takes the change back plus the number of files (that one runs on PostgreSQL only)
- Deletes follow the foreign keys: owned rows cascade, bookings (`time_entries`) never do; use `accounts/src/deletion.rs`
- Seed passwords: members use `password123`, superadmin uses `superadmin`
