# Development

## Setup

Needs Docker (for PostgreSQL), Rust (the version in `backend/Cargo.toml` or newer)
and Node 24 or newer.

```bash
make run
```

That creates `.env`, installs the packages, starts PostgreSQL on port 5433,
applies the migrations and starts the backend on
<http://localhost:3000> and the web app with hot reload on
**<http://localhost:5173>**. `make help` lists all targets.

Without Make:

```bash
cp .env.example .env
docker compose up -d --wait postgres

# terminal 1: the backend
cd backend
export DATABASE_URL=postgres://acta:acta@localhost:5433/acta_tempus   # as in .env
cargo run -- migrate
cargo run

# terminal 2: the web app
cd webui
npm ci
npm run dev -- --port 5173
```

The program reads its settings from the environment, not from `.env`; Make passes
them on. All settings: [docker.md](docker.md#configuration). Vite forwards the
calls to `http://localhost:3000`; `ACTA_BACKEND` names another backend.

### Demo data

An empty database gets the organisation **Nordlicht Demo GmbH** (`org-demo`) when
the backend starts. All people and customers are fictional.

| Name          | Email                    | Role           | Password      |
| ------------- | ------------------------ | -------------- | ------------- |
| Super Admin   | `superadmin@example.com` | platform admin | `superadmin`  |
| Nora Fabel    | `nora@example.com`       | orgadmin       | `password123` |
| Kai Sample    | `kai@example.com`        | member         | `password123` |
| Mira Probe    | `mira@example.com`       | member         | `password123` |
| Lina Muster   | `lina@example.com`       | member         | `password123` |
| Finn Beispiel | `finn@example.com`       | member         | `password123` |

To start over: `docker compose down -v` (deletes the volumes), then `make run`.

## Commands

In `webui/`:

```bash
npm run dev          # web app with hot reload
npm run check        # types (svelte-check)
npm run lint         # Prettier and oxlint, changes nothing
npm run format       # format all files
npm run test         # vitest: the pure rules in tests/rules/
npm run test:e2e     # Playwright (e2e/) against the built program
npm run build        # the static web app → build/
npm run build:embed  # the same, then into backend/crates/server/dist
npm run gen          # generated code from proto/
```

In `backend/`:

```bash
cargo run                   # the backend on :3000
cargo run -- migrate        # apply migrations and end
cargo test --workspace      # tests of all crates
cargo clippy --workspace --all-targets
cargo fmt --all
```

In the root, `node scripts/deps.mjs audit` looks for known vulnerabilities in the
dependencies and `node scripts/deps.mjs outdated` for newer versions (`make audit`,
`make outdated`).

## Tests

- **Rules and crates:** `cargo test --workspace`. A test that needs a database makes one of
  its own and removes it again: an SQLite file, so nothing has to run beside it. With
  `TEST_DATABASE_URL=postgres://acta:acta@localhost:5433` it is a database `acta_t_…` on
  that server (`make deps`). Run both when you change a statement.
- **Browser:** `make e2e` builds the program with the web app inside and runs
  Playwright against it, on port 4173 and the database `acta_tempus_e2e`, which is
  emptied before every run. `E2E_BASE_URL` points the tests at a running
  installation instead (e.g. `make cluster` on :3100), `E2E_BROWSER_CHANNEL=chrome`
  uses the installed Chrome. On SQLite: `E2E_DATABASE_URL=sqlite:/tmp/acta_e2e`, after
  `cargo build -p acta-platform --features testdb --example sql`, which writes the
  fixtures.
- **CI** (`.gitea/workflows/ci.yml`) runs everything on every push, on PostgreSQL and on
  SQLite, and checks that the generated code is checked in.

Run locally what your change touches (`cargo test -p acta-leave`,
`npm run test:e2e -- leave.spec.ts`); CI does the rest.

## Conventions

- **Language:** the UI is German by default and English, texts in
  `webui/src/lib/i18n/messages/` (`i18n.t('key')`); URL paths, code and
  documentation are English.
- **Time:** durations are seconds (`duration_sec`, `durationSec`), instants epoch
  milliseconds in the database and the app, `Timestamp` in the contract. A day is
  local midnight in the zone of `TZ` in the database, `YYYY-MM-DD` in the contract.
- **IDs:** `new_id("prefix")` from `backend/crates/platform/src/ids.rs`; the
  prefixes are in [database.md](database.md).
- **Settings** are read in `backend/crates/platform/src/config.rs` and nowhere else.
- **Rules** (what is allowed, how leave and working time are counted) go into the
  crate `rules`: plain functions without clock, database or network, with their
  tests beside them.
- **Writes** of time entries, customers, projects and activities have one place
  each ([database.md](database.md#conventions)).
- **Unsafe code and `unwrap()`** are refused by the lints outside of tests.
- **Runes only** in Svelte (`$state`, `$derived`, `$effect`, `$props`), no stores of
  `svelte/store`.
- **Dates and times** are entered with `webui/src/lib/components/datetime/`, never
  with the browser's own date fields; lists to choose from with the shadcn-svelte
  Select, never `<select>`.
- **Password managers** stay out of every field except the ones of the sign-in
  (`webui/src/lib/no-fill.ts`): `Input` takes care of it, a raw `<input>` spreads
  `{...noFill()}`.
- **A change people notice** gets a line in both changelogs
  ([release.md](release.md)).

## Add a call

1. **Contract:** describe it in `proto/acta/<area>/v1/`, then `npm run gen` in
   `webui/`. That writes the code for the browser (`webui/src/lib/gen/`) and the
   description the crate is built from (`backend/crates/<area>/<area>.binpb`).
   Check in both.
2. **Backend:** implement it in the area's `rpc.rs` or `rpc/`. That code only
   translates between the messages and the area; the work is a function beside it.

   ```rust
   async fn delete(
       &self,
       ctx: RequestContext,
       r: ServiceRequest<'_, pb::CustomersServiceDeleteRequest>,
   ) -> ServiceResult<pb::CustomersServiceDeleteResponse> {
       let me = actor(&ctx)?;
       write_master_data(&self.0, me.org()?, &Writer::app(&me.id), async |w| {
           master_data::delete_customer(w, r.id).await
       })
       .await
       .map_err(gone)?;
       Response::ok(pb::CustomersServiceDeleteResponse::default())
   }
   ```

   The organisation comes from the signed-in account (`me.org()?`), never from the
   request.

3. **Access:** a line in the area's `ACCESS`
   ([auth-roles.md](auth-roles.md#checking-access)). A call without one is refused.
4. **Web app:** a function in `webui/src/lib/calls/` that turns the messages into
   the app's own types. After a write, the caller awaits `refreshAll()` from
   `webui/src/lib/refresh.svelte.ts`.

If other devices should notice the change, publish an event after the commit
(`app.events.publish(user_id, UserEvent::Timer)`).

Fields and calls are only added, never renumbered or given another meaning: during
an update pages of the previous version still call the new backend.

## Add a page

`webui/src/routes/<name>/+page.svelte`, plus a `+page.ts` if it loads something:

```ts
import { summarize } from "#lib/calls/entries.js";
import type { PageLoad } from "./$types";

export const load: PageLoad = async () => {
  const { spentByProject } = await summarize({ spent: true });
  return { spentByProject };
};
```

The account, the organisation, master data and people are already there from the
layout (`await parent()`). What changes while the page is open, a filter for
example, is loaded in the component with `browserQuery()`. A page that not everybody
may see checks it in a `+layout.ts`, as `/admin` and `/settings` do. Add it to
[routes.md](routes.md).

Forms use `createForm` from `webui/src/lib/form.ts` with a valibot schema from
`webui/src/lib/schemas/`; what the backend says about a field appears at the field.

Components from shadcn-svelte are in `webui/src/lib/components/ui/` and are added
with its command line in `webui/`, where `components.json` configures it.

## Change the schema

1. Write `backend/crates/platform/migrations/NNNN_name.sql` with the next number.
   Plain SQL; it must work with the code of the previous release, because both run
   side by side during an update: add first, rename or remove in a later release.
2. Write its twin with the same name in `backend/crates/platform/migrations-sqlite/`. SQLite
   changes a column only by copying its table (sqlite.org/lang_altertable.html); names of
   people and things are `collate names`.
3. `cargo run -- migrate` applies it.
4. Adjust the queries, and the demo data in `backend/crates/signup/src/demo.rs` if it
   needs the new columns.
5. Update [database.md](database.md).

A migration that is in `main` never changes again. A database that has already
applied yours while you were still writing it refuses the changed file: start over
with `docker compose down -v`.

## Add an ability

1. Add it to `Ability` and to the roles in `backend/crates/rules/src/permissions.rs`.
2. Add the same name to `webui/src/lib/permissions.ts`.
3. Use it: `Need::Can(…)` in `ACCESS`, `me.require(…)?` in the area, `can(…)` in the
   app.
4. Update the table in [auth-roles.md](auth-roles.md#roles).

## Looking inside

```bash
docker compose exec postgres psql -U acta -d acta_tempus   # SQL shell
RUST_LOG=debug cargo run                                   # everything the backend says
RUST_LOG=info,sqlx=debug cargo run                         # with every query
```

Without `DATABASE_URL` the program uses SQLite: `cargo run` then needs no Docker, and keeps
`acta-tempus.db` in the current directory, on Windows in `%LOCALAPPDATA%\ActaTempus`
(`DATA_DIR` names another place).

A call in the browser's network tab is binary. The backend answers JSON as well,
for trying something out by hand:

```bash
curl -s http://localhost:3000/acta.signup.v1.SignUpService/Status \
  -H 'Content-Type: application/json' -d '{}'
```

Recommended extensions for VS Code are in `.vscode/extensions.json`.
