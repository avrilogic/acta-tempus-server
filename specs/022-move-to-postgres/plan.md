# Plan 022

**Constitution check.** I: the way from one process to several replicas; nothing new is kept
in a process. II: a command on the computer itself, no call. III: rows are copied with their
history as they are, or none of them; the source stays. IV: a day is the same instant in
both, so `TZ` must stay the same; guide and command say so. V: a test moves a file with a
row in every table to PostgreSQL and compares each value (CI); what needs no PostgreSQL runs
on SQLite as well. VI: messages German and English, code English. VII: drivers only in
`platform/src/db/`. The tables with one write path get rows from `db/transfer.rs` too: it
copies them with their history and knows none of them by name.

## Where

| File                                   | What                                                                    |
| -------------------------------------- | ----------------------------------------------------------------------- |
| `platform/src/db/transfer.rs`          | new: checks both sides, copies, compares; the reason why not is a value |
| `platform/src/db/{sqlite,postgres}.rs` | opening the file for reading alone; the options of an address           |
| `server/src/move_to.rs`                | new: the sentences for people, what to do next                          |
| `server/src/commands.rs`               | `move-to <address>`                                                     |

## How

1. **Source.** The file is opened with `locking_mode=exclusive`: SQLite then needs the lock of
   the whole file, and gets it only when no other connection has the file open, in this or in
   another container. `query_only` refuses every write. `who_answers` comes first, because its
   message is the clearer one.
2. **State.** The highest number in `_sqlx_migrations` counts, not the list: SQLite began with
   `0001_init`, which is `0015` there. File and program must agree before the target is
   touched.
3. **Target.** No tables: `postgres::migrate`. Tables: the highest number must be the same and
   every table empty. No `_sqlx_migrations` means that the tables belong to something else.
4. **Copy.** The tables in the order of their foreign keys, from `pragma_foreign_key_list`; no
   list in the code, so a new table comes along by itself. The types come from PostgreSQL's
   catalog: `insert into t (…) select c0::<type>, … from unnest($1::text[], $2::bigint[], …)`,
   a thousand rows at a time. JSON goes over as text and is read by PostgreSQL.
5. **Numbers.** `sqlite_sequence` has the highest number ever given, not only the highest that
   is there. `setval` takes that for the column with a sequence.
6. **Compare** `count(*)` per table in both, then commit.

A type that the copy does not know is an error, never a guess. The test fails for a table
without a row in its data, so a migration with a new table reminds of it.

## What can go wrong

| Risk                                                  | Answer                                                          |
| ----------------------------------------------------- | --------------------------------------------------------------- |
| The program still runs, entries get lost              | port asked, lock of the file                                    |
| Somebody starts the program again without the setting | the command ends with what to write; the log names the database |
| A value that PostgreSQL refuses (a NUL in a text)     | everything back, the message names the table                    |
| Another `TZ` at the new place moves the days          | command and guide say that it stays                             |
| Another process writes into the target meanwhile      | the numbers of rows differ or a key is there twice: all back    |
