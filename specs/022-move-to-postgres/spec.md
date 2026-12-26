# 022: From SQLite to PostgreSQL: the data moves along

**Created**: 2026-12-26 | **Status**: built

## Why

Since [specs/021](../021-windows/spec.md) ActaTempus starts without a database server and
keeps its data in a file. Several servers side by side need PostgreSQL. Whoever starts
small and grows had no way there: the guide said that the data of the file does not move
over.

## What people get

**US1: one command moves everything (P1).** Somebody runs ActaTempus on their PC or as a
Windows service, creates an empty PostgreSQL database and calls
`acta-tempus move-to postgres://…`. After that they name this database in the settings,
start again, and find everything: people with their passwords, organisations, entries with
their history, leave, API keys, reports. Nobody signs in again.

**US2: a move that fails changes nothing (P1).** Whatever stops it, the PostgreSQL database
has no row of it, the file is as before, and ActaTempus starts with the file as if nothing
had happened. The message says what is in the way and what to do.

## Requirements

- **FR-001** `move-to <address>` copies all rows of all tables from the SQLite file of this
  installation into the PostgreSQL database of the address.
- **FR-002** All or nothing: one transaction. Before it ends, the number of rows of each
  table is compared; a difference takes everything back.
- **FR-003** The file is only read.
- **FR-004** The target is empty: a database without tables, which gets them from this
  program, or one with the tables of the same version and no row in any of them. Anything
  else is refused, and then not even a table is created.
- **FR-005** Both have the same state of the tables. A file that this version has not
  updated yet is refused with a hint at `migrate`.
- **FR-006** ActaTempus must not run on the file meanwhile, because what somebody records
  then would be missing in the target. The command notices it, also in another container.
- **FR-007** Numbers go on where they were: a report or a change after the move never gets a
  number that was there before, also not one that was deleted.
- **FR-008** Every value arrives as it was: days, instants, fractions, text with any
  character, JSON, empty values.
- **FR-009** At the end the command says how much moved, that the file is still there, that
  the uploads did not move and where they are, and what to set now.
- **FR-010** The password in the address is never printed or logged.

## Decisions

- **D1 The command creates the tables** when the database has none. Otherwise people would
  have to start ActaTempus on it once, and that already writes a row.
- **D2 It does not change the settings.** Where `DATABASE_URL` stands differs (`config.env`,
  Compose, Kubernetes), and the target is often another computer. The command says what to
  write.
- **D3 Uploads stay.** They are in the `storage`, files or S3, under the same names with both
  databases. Whoever changes the computer copies the folder.
- **D4 Everything is copied,** also sessions and counters: a table left out would be an
  exception to explain, and nobody gains from signing in again.

## Not part of it

- The way back from PostgreSQL to a file.
- Moving into a database that has data, or joining two installations.
- Moving uploads between folder and S3.
