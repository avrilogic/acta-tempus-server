# Architecture

ActaTempus is one Rust program. It serves the API (Connect, binary protobuf),
the MCP service for agents, uploads, downloads and exports, and the web app: a
static SvelteKit app that is built into the program. It needs a place for files and
PostgreSQL, or keeps its data in a file of its own (SQLite).

```
Browser ──┐                          ┌── PostgreSQL   data, live events, counters
Agent ────┼── acta-tempus :3000 ─────┤
          │   (one or more replicas) └── storage      directory or S3 bucket
```

It is stateless: several replicas run side by side without knowing each other.
Nothing that must survive is kept in memory or on the local disk
([feat/multi-node](feat/multi-node/02_plan.md)). With SQLite there is one replica: it alone
may use the file.

| Layer    | Technology                                                                              |
| -------- | --------------------------------------------------------------------------------------- |
| Program  | Rust, axum, connectrpc, sqlx (plain SQL), jiff (time), argon2                           |
| Contract | Protocol Buffers in `proto/`, code generated with buf                                   |
| Web app  | SvelteKit 3 as a static SPA, Svelte 5 (runes), Tailwind CSS 4, shadcn-svelte, Hugeicons |
| Forms    | Superforms with valibot schemas                                                         |

## Where things are

| Directory                             | Content                                                                 |
| ------------------------------------- | ----------------------------------------------------------------------- |
| `proto/`                              | the API's contract, one package per area (`acta.entries.v1`, …)         |
| `backend/crates/`                     | the program, one crate per area                                         |
| `backend/crates/platform/migrations/` | the database migrations, for SQLite in `migrations-sqlite/`             |
| `webui/`                              | the web app and its tests                                               |
| `deploy/`                             | Compose files and the Helm chart                                        |
| `scripts/`                            | generating code, embedding the web app, checking dependencies, releases |
| `specs/`, `docu/feat/`                | feature specs, the newer and the older ones                             |

### The crates

| Crate      | Content                                                                      | May use                         |
| ---------- | ---------------------------------------------------------------------------- | ------------------------------- |
| `rules`    | pure rules: permissions, working time, leave, agents; no clock, no I/O       |                                 |
| `platform` | configuration, pool, migrations, time zone, events, errors, storage, session |                                 |
| `accounts` | sign-in, sessions, memberships, invitations, organisations, administration   |                                 |
| `agents`   | API keys, reports and their way to postgate                                  |                                 |
| `entries`  | time entries, history, timer, customers, projects, activities, live events   | `accounts`                      |
| `leave`    | leave, leave account, holidays                                               | `accounts`                      |
| `worktime` | attendance, contracts, models, recording modes, special days, reminders      | `accounts`, `entries`, `leave`  |
| `files`    | documents, screenshots, logo, a person's report, exports                     | `accounts`, `agents`            |
| `signup`   | sign-up, first setup, demo data                                              | `accounts`, `entries`           |
| `mcp`      | the MCP service and its tools                                                | `agents`, `entries`, `worktime` |
| `server`   | the program: wiring, access, HTTP, what runs by the clock, the web app       | all                             |

Every area may use `rules` and `platform` as well.
`backend/crates/server/tests/architecture.rs` holds these edges, and which file
may write the tables that have one write path
([database.md](database.md#conventions)).

## The database

Areas talk to a port, `backend/crates/platform/src/db/`, and never to a driver
(`architecture.rs` holds it). Behind it is PostgreSQL or SQLite, by `DATABASE_URL`; without
one it is SQLite, in `acta-tempus.db` in the data directory.

- **One text per statement,** in PostgreSQL's words. `dialect.rs` says the few that only
  sound different (casts, `= any($1)`, `for update`, JSON) in SQLite's. What only
  PostgreSQL has (writing in `with`, `distinct on`, `lateral`, `now()`) is not used.
  `db::sql(postgres, sqlite)` takes two texts where nothing else helps.
- **Locks.** `db::lock` is an advisory lock of the transaction. On SQLite a transaction is
  the only one that writes, from its beginning: nothing in it may wait for a network.
  `db::Held` holds a key during such a wait, `db::ProcessLock` for as long as the process
  lives.
- **Events** travel over `LISTEN`/`NOTIFY`, on SQLite inside the process.
- **Values.** Days are `timestamptz` there and epoch milliseconds here, both read as
  `Midnight`; JSON is `jsonb` or text; lists are arrays or JSON.

`server/tests/statements.rs` prepares every statement on the database of the tests, so one
that SQLite does not know fails before anybody runs it.

## A call

```
webui/src/routes/(app)/time/+page.ts          load() of a page, or a button
  → webui/src/lib/calls/entries.ts      the only code that sees messages
    → webui/src/lib/api.ts              the client, binary protobuf
      → POST /acta.entries.v1.EntriesService/List
        → server/src/http.rs            same origin?
        → server/src/access.rs          session → Actor; may this account make this call?
        → entries/src/rpc/entries.rs    message ↔ types of the area
          → entries/src/entries.rs      what the call does
            → rules/                    the decisions that need no database
```

- **Access** is decided before the call runs: every area lists its calls with
  what they need, and a call without a line is refused
  ([auth-roles.md](auth-roles.md)). What depends on the row (own entry, own
  organisation) is checked by the area itself.
- **Every query is scoped** to the active organisation of the account. A platform
  admin reaches other organisations only through the calls of the admin area.
- **Errors** are the ones of `backend/crates/platform/src/error.rs`. They become
  Connect codes: `aborted` means somebody else changed the row in the meantime,
  `resource_exhausted` a limit. Everything unexpected is logged and answered with
  "internal error".

Plain HTTP exists where the body is a file (`/api/documents`, `/api/screenshots`,
`/api/org/logo`, `/api/reports`, `/api/export`), for the probes and for `/mcp`;
the list is in [routes.md](routes.md#http-addresses).

## The web app

A static single-page app: no server rendering, no form actions. The program
answers every path that is no file and no API with `index.html`.

- `webui/src/routes/(app)/+layout.ts` decides where a visitor or an account without an
  organisation goes. `webui/src/lib/frame.ts` loads what every page needs (the
  account, master data, people, today's clock) once, not with every page.
- `webui/src/lib/calls/` turns messages into the types of the app
  (`webui/src/lib/types.ts`). Pages and components import from there, never from
  the generated code in `webui/src/lib/gen/`.
- After a change, `refreshAll()` from `webui/src/lib/refresh.svelte.ts` loads the
  frame, the page and every open `browserQuery()` again.
- The rules in `webui/src/lib/` (permissions, leave, dates) only decide what the
  app shows. The backend decides what is allowed.

An open page asks every minute whether a new version is out; its next navigation
then loads the new app.

## Live events

A write that other devices should see publishes a hint with `pg_notify`. Every
replica listens and passes it to the open streams of the account
(`acta.entries.v1.LiveService/Events`); the browser then loads what changed. An
event carries only the account and what kind of thing changed, so a lost one costs
a reload and no data.

The stream says something at least every 25 seconds and checks the session while
doing so. When a replica stops, it ends its streams; the browser connects to
another one and loads the page's data again (`webui/src/lib/stopwatch.svelte.ts`).
A proxy in front must not buffer the stream.

## What runs by the clock

Every replica runs all of it each minute
(`backend/crates/server/src/schedule.rs`); a job claims its slot in the database
or can be done twice without harm:

- holiday import, by the schedule in `holiday_sync_config`
- reminders (forgotten timer or clock, missing time, leave about to lapse) and
  removing notifications older than 90 days
- reports to postgate and what comes back; the feed itself is held open by one
  replica
- the mail of the day, and mails that wait ([mail.md](mail.md))
- removing expired counters

## Files

Documents, screenshots, logos and the screenshots of reports go through
`backend/crates/platform/src/storage.rs`: into a directory (`STORAGE_DRIVER=fs`)
or an S3 bucket (`s3`). Replicas on several machines need a shared directory or a
bucket. The rows are in the database, so a backup needs both.

## Demo data

An empty database gets the organisation "Nordlicht Demo GmbH" with a few people,
projects and bookings when the program starts
(`backend/crates/signup/src/demo.rs`), except in production; there only with
`ALLOW_DEMO_SEED=1`. The logins are in the
[README](../README.md#quick-start).
