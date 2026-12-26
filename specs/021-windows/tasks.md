# Tasks 021

## The port and SQLite (US3 first: nothing changes for PostgreSQL)

- [x] T001 Constitution 2.1.0: PostgreSQL for several replicas, SQLite for one process
- [x] T002 `platform/src/db/`: port, values, dialect, both drivers, with tests of the dialect
- [x] T003 `migrations-sqlite/0001_init.sql`; test that both schemas agree
- [x] T004 `platform`: sessions, settings, notifications, counters, events, regions, `Midnight`
- [x] T005 `entries`: entry store, history, master data, timer
- [x] T006 `accounts`, `signup`
- [x] T007 `leave`, `worktime`
- [x] T008 `agents`, `mcp`, `files`; no network inside a transaction
- [x] T009 `testdb` for both; test that prepares every statement; `architecture.rs`

## The program on one computer (US1, US4)

- [x] T010 Settings: `config.env`, defaults for Windows, zone fixed at the first start
- [x] T011 Commands `backup`, `restore`, `admin`; daily backup and before migrations
- [x] T012 Double click: browser, window, second start, port taken

## The service (US2)

- [x] T013 `install`, `uninstall`, service, rights, firewall

## Release

- [x] T014 `LICENSE`, notices of all packages
- [x] T015 `windows.yml`, package, `ci.yml` with both databases
- [x] T016 `docu/deploy/windows.md`, `docu/docker.md`, `docu/architecture.md`, `docu/database.md`,
      `docu/release.md`, `CLAUDE.md`, both changelogs
- [x] T017 From an empty folder: start, sign up, restart; service in a clean Windows (Sandbox)
