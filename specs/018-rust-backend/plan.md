# Implementation Plan: A new engine under the same interface

**Branch**: `rust-backend` | **Date**: 2026-12-25 | **Spec**: [spec.md](spec.md)

## Where it ends

One program, `acta-tempus`: Connect API, `/mcp`, files and exports, schedulers,
the static SvelteKit build inside. PostgreSQL beside it, files on a volume or in
S3. No Node, no Valkey.

**A piece is built once, in the shape it keeps** (the rule of an earlier project's
migration). What only bridges the change stays thin and is thrown away.

## The way there

| Phase | What | What goes |
| ----- | ---- | --------- |
| 1 | The whole backend in Rust, beside the old one on the same database, proved with the API tests | – |
| 2 | The interface as a static SvelteKit 3 app in `webui/`: calls instead of `load` on the server and form actions, queries per page instead of the 90-day bundle | tRPC, form actions, server-side rendering |
| 3 | The program serves the app; image, CI, docs | Node, Drizzle, Valkey |

There was to be a phase with the new server in front that passed unknown requests
on to Node, and pages moving one by one. The decision for a static app made it
pointless: it would have been built to be thrown away.

## Layout

```
proto/acta/<area>/v1/<area>.proto   the contract, one package per area
backend/                  cargo workspace
  crates/rules            pure rules, no IO: permissions, days and zones, leave, worktime, agent, master data, changelog
  crates/platform         config, pool, migrations, ids, errors, events, notifications, sessions and actor, storage, rpc helpers
  crates/accounts         sign-in, sessions, memberships, invites, organisations, administration, platform settings
  crates/entries          entry-store, history and undo, queries, timer, live events, master data with history
  crates/leave            holidays, leave, leave requests, leave account
  crates/worktime         attendance, recording modes and models, contracts, special days, reminders
  crates/agents           API keys, agent reports, postgate
  crates/mcp              /mcp with its tools
  crates/files            documents, screenshots, logo, exports, a person's report
  crates/signup           sign-up, onboarding, demo data
  crates/server           wiring, access, HTTP, the web app inside, the program
webui/                    the interface: SvelteKit 3, static
  src/lib/calls           one file per area: the calls, and what comes back as the types the pages use
  src/lib/gen             generated from proto/
  e2e, tests              Playwright, vitest
```

A crate per area with its own part of the contract (`build.rs` generates messages
and service traits from the checked-in descriptor set `<area>.binpb`, written by
`npm run gen` in `webui/`), so that areas are built side by side and a change
compiles fast. Which area may use which is a table in
`crates/server/tests/architecture.rs`.

## The starter template, and where this differs

Same: axum, Connect with connectrpc and buffa, sqlx on PostgreSQL, `proto/` with
checked-in descriptor sets and generated code, the lints, aws-lc-rs, `webui/` with
connect-web in binary form, `scripts/gen.mjs` and `scripts/deps.mjs`, the image
(distroless, the web app built in), the workflows.

| Here | Template | Why |
| ---- | -------- | --- |
| A crate per area, each with its part of the contract | three crates: api, core, server | eleven areas with 200 calls; in one crate every change compiles all of it |
| Pure rules in `acta-rules`, but no ports and adapters | a core that knows storage only as traits | a booking is several steps in one transaction under the person's lock; a trait around that would hide what must be seen |
| `jiff` | `time` | daylight saving and zone rules decide what a working day is |
| Rights in one table by the path of the call | in each handler | one place to read, and what is missing there is refused |
| PostgreSQL 17 | 19 | the live database; its upgrade is a step of its own |
| Prettier, oxlint and Playwright in the browser | none of them | the project had them, with a suite worth keeping |

## Rules for the port

1. **The TypeScript is the specification.** Read the whole source file before
   writing its counterpart; port behaviour, order of checks, status codes, German
   messages and comments that explain a *why*. No new features, no "improvements"
   to behaviour. A bug you find is ported as it is and listed in `findings.md`.
2. **Names stay**: module and function names are the TypeScript ones in
   snake_case (`entry-store.ts` `createEntries` → `entries::entry_store::create_entries`).
   Whoever needs a function of another crate can guess it.
3. **Locks stay**: the same advisory lock keys (`hashtext('acta:…')`), the same
   `for update`/`for share`, in the same order. Both backends write to one database.
4. **SQL**: `sqlx::query_as` with `FromRow` structs, bound parameters only; no
   compile-time checked macros (they need a database to build). List queries have
   an explicit `ORDER BY`. Fewer round trips than before are welcome when the
   result is the same: join, `= any($1)`, CTEs.
5. **Transactions**: functions that take part in a caller's transaction take
   `&mut PgConnection`; others take `&PgPool`.
6. **Time**: an instant is `i64` epoch milliseconds inside (as in the tables); a
   calendar day is `jiff::civil::Date` in the rules and local midnight as
   `timestamptz` in the tables, converted only by `platform::zone` in the zone of
   `TZ`. Columns of type `timestamptz` are read and bound as
   `platform::zone::Midnight`.
7. **Errors**: `platform::error::Error`: `invalid` 400, `unauthenticated` 401,
   `forbidden` 403, `not_found` 404, `conflict` 409, `fault` 500 (logged, never
   shown). Texts are the ones the user sees today.
8. **Rights**: an `Actor` comes from the session interceptor. `server/access.rs`
   names the ability of every call; what is not in the table is refused. Checks
   inside the functions stay as well: scoping an id to the organisation is the
   function's job.
9. **No `unwrap`/`expect`** outside tests and start-up; no `unsafe`; clippy with
   `-D warnings`.
10. **Tests**: rules get unit tests ported from `e2e/*-rules.spec.ts` with the
    same cases. What an API test in `e2e/` covers gets no second test in Rust.

## The contract

- Package `acta.<area>.v1`, buf lint `STANDARD`. The service of a tRPC router is
  `<Router>Service`, the call its procedure's name in PascalCase: `entries.list` →
  `acta.entries.v1.EntriesService/List`. Field names are those of today's
  input and output in snake_case, so JSON has the names of today.
- Instants are `google.protobuf.Timestamp`, calendar days are `string` in ISO
  form, durations `int32 …_sec`, versions `int32`. No `int64`, so the browser
  gets no `bigint`. What may be absent is `optional` or a message.
- Closed sets are enums with an `UNSPECIFIED`.
- A refusal is a Connect code with today's German sentence.

## Decisions

- **Migrations** are plain SQL in `crates/platform/migrations/`, applied by sqlx.
  They are Drizzle's files, unchanged. A database that has Drizzle's list but not
  sqlx's is taken over: the first n files count as applied, n being the rows in
  that list. Drizzle's table stays, so 0.3 can be deployed again (FR-007).
- **Events**: `pg_notify('acta_ev', {userId,type})`. A listener per process; lost
  events cost a refresh, not correctness.
- **Counters** (failed sign-ins, `/mcp` limits): table `rate_counters`, unlogged,
  with the keys Valkey had.
- **Passwords**: Argon2 with the parameters of today's hashes.
- **The app is served by the program**: `/acta.…`, `/api/` and `/mcp` are its own,
  everything else is a file of the build or `index.html`. Hashed files are cached
  for good, `index.html` is asked for each time (`crates/server/src/webui.rs`).
- **What a page shows is asked for by the page.** The frame of all pages carries
  who one is, the master data and today's entries, nothing more.
- **Rules on both sides**: the web app keeps the rules it needs to answer while one
  types (date grammar, overlap, permissions for what to show). The server decides.

## Constitution Check

| Principle | How |
| --------- | --- |
| I. Replicas are stateless | Nothing kept in memory but caches with a version from the database. Valkey goes, its two uses move to PostgreSQL. |
| II. Access on the server | One interceptor, one table, refused unless named; ids scoped as today. |
| III. Bookings are never lost | One write path for entries per backend, the same locks; no cascade changed; expand-only migrations. |
| IV. Time is unambiguous | Rule 6. The zone is a value handed to the rules, not process state. |
| V. Every flow has a test | The suite (now `webui/e2e/`) is the acceptance test: old expectations, new program. |
| VI. German interface, English code | Unchanged. |
| VII. The code keeps its borders | New with this feature; `crates/server/tests/architecture.rs`. |

The constitution's stack changes with this feature (version 2.0.0: the stack, and
what the principles say about Valkey and form actions).
