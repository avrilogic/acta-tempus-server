# Plan 021

**Constitution check.** I (stateless replicas): one process with a file is new. Principle I is
widened for it (2.1.0): several replicas need PostgreSQL, one process may use SQLite; the
rest holds for both. II: no call changes. III: an update makes a backup before it changes
tables; uninstalling keeps the data. IV: the zone is fixed at the first start. V: the
database tests run on both databases, the browser suite too in CI. VI: messages to people
are German and English, code English. VII: areas know the port, only `platform/src/db/`
knows a driver, held by `architecture.rs`; no `unsafe`.

## The port: `platform/src/db/`

Areas call `db::query`, `db::query_as`, `db::query_scalar` with the methods they know from
sqlx, on a `Pool`, a `Transaction` or a `&mut Connection`. No area names a driver.

| File          | What                                                                              |
| ------------- | --------------------------------------------------------------------------------- |
| `mod.rs`      | `Pool`, `Connection`, `Transaction`, `Executor`, opening, migrating               |
| `query.rs`    | the statement with its values; `sql(…)` for one text per database                 |
| `value.rs`    | what can be bound, how each database gets it                                      |
| `dialect.rs`  | PostgreSQL words → SQLite words, a closed list of rules                           |
| `postgres.rs` | the driver PostgreSQL: migrations in `migrations/`                                |
| `sqlite.rs`   | the driver SQLite: options, collation, migrations in `migrations-sqlite/`, backup |

- **One text.** A statement is written in PostgreSQL's words. `dialect.rs` turns the few that
  only sound different into SQLite's: casts, `= any($n)`, `for update`, `unnest`, JSON made
  from rows. The result is kept, a statement is translated once. A statement that used what
  only PostgreSQL has (writing inside `with`, `distinct on`, `lateral`) says the same in words
  both know. Two texts for one statement would be two behaviours to keep alike.
- **Two texts where that is not possible:** `db::sql(postgres, sqlite)`, at a handful of places.
- **A test reads the sources**, finds every statement and prepares it on SQLite. A statement
  that does not fit fails before anybody runs it.
- **Locks:** `db::lock(tx, key)` is an advisory lock on PostgreSQL. On SQLite a transaction
  begins with `BEGIN IMMEDIATE`, so it is the only writer already.
- **No waiting inside a transaction on the network.** On SQLite that would stop every other
  writer. The jobs that did it take `db::Held`: a transaction with its lock on PostgreSQL, a
  key in the pool and writes of their own on SQLite.
- **Events:** `LISTEN`/`NOTIFY` on PostgreSQL; on SQLite the channel of the process.
- **Types:** instants of days are `timestamptz` there and epoch milliseconds here, both read
  as `Midnight`; JSON is `jsonb` there and text here.
- **Order and case:** names have collations of our own on SQLite, the order of a dictionary
  and one without upper and lower case, because its `lower()` knows only ASCII. Where `null`
  can come up in an order, the statement says `nulls first` or `nulls last`.

Schema: `migrations-sqlite/0001_init.sql` is today's schema. From now on a change of the
tables has a file in each directory; a test compares tables, columns and `not null` of both.

## Settings

`Config::load()` (new) reads in this order: environment, `config.env` in the data directory,
defaults. The defaults on Windows are those of FR-004. `TZ` comes from jiff
(`TimeZone::system()`, which maps the Windows name to IANA).

## Program

`server/src/commands.rs`: `serve`, `migrate`, `healthcheck` as before; new `backup [folder]`,
`restore <folder>`, `admin <email>`; on Windows `install`, `uninstall`. Without a command:
`serve`, and on Windows without `DATABASE_URL` also the browser and the window.

`server/src/windows.rs` (only Windows): the service with the crate `windows-service` 0.8
(MIT or Apache-2.0), account `NT SERVICE\ActaTempus`, delayed start, restart after a failure,
rights of the directory with `icacls`, firewall rule with `netsh`.

`server/src/backup.rs`: `VACUUM INTO` every day into `backups/`, seven kept, and before
migrations. The full backup adds the uploads.

`APP_VERSION` becomes part of the program when it is built; the variable still wins.

## CI and release

`.gitea/workflows/windows.yml`: on a tag, and on `main` when something under `backend/` or
the workflow changed. Linux container, target `x86_64-pc-windows-gnu` with mingw-w64 from
Debian. `scripts/windows-package.mjs` makes
`acta-tempus-X.Y.Z-windows-x64.zip` (program, `LICENSE`, notices of all packages, a short
readme) and attaches it to the Gitea release. `ci.yml` runs the database tests on both
databases.

## What can go wrong

| Risk                                                   | Answer                                                             |
| ------------------------------------------------------ | ------------------------------------------------------------------ |
| A statement means something else on SQLite             | the same tests on both; the browser suite on SQLite                |
| `SQLITE_BUSY` under load                               | WAL, `BEGIN IMMEDIATE`, waiting up to 10 s                         |
| A deployment loses its `DATABASE_URL` and starts empty | the log and the start page of the platform admin name the database |
| Two programs on one file                               | the second finds the port taken; SQLite's own locks behind that    |
| A new table is forgotten in one directory              | the test that compares both schemas                                |
