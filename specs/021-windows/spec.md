# 021: ActaTempus on one's own computer: SQLite, and a program for Windows

**Created**: 2026-12-26 | **Status**: built, in `main` since 2026-12-26

## Why

Whoever wants to run ActaTempus needs Docker and a PostgreSQL today. That is too much
for one person on one PC, and for a small office with one Windows server.

The owner, 2026-12-26: it is very important to them that people can run the server
themselves, as a program on a Windows PC or on a Windows server.

## Clarifications

Asked and answered on 2026-12-26:

- **Which database comes with it?** None to install. "An adapter layer, ports and
  adapters for the database and for storage, and then SQLite beside PostgreSQL. SQLite is
  the default when I run it without naming a PostgreSQL; the configuration chooses."
  This replaces the premise of the task, that a second data layer is out.
- **Which licence?** AGPL-3.0. Since 2026-12-27 FSL-1.1-ALv2 (`LICENSE`).
- **May CI build the package from the branch once?** Yes.

## What people get

**US1: one person starts it with a double click (P1).** They download one program and open
it. The browser shows the page to sign up. Nothing else is installed and nothing is asked.
After a restart of the computer and another double click everything is still there.

**US2: a team runs it on a Windows server (P1).** One command installs it as a service. It
starts with the computer, before anybody signs in, and answers other computers when that
was asked for.

**US3: whoever wants more names a PostgreSQL (P1).** With `DATABASE_URL` it is the
ActaTempus of before: several replicas, live events between them. Existing installations
notice nothing.

**US4: nothing gets lost (P1).** An update replaces the program and keeps the data. There is
a backup every day and one before every change of the tables, a command for a full backup
and one that puts it back. Uninstalling leaves the data and says where it is.

**US5: the same on Linux (P3).** The program without a database works there as well, also
as a container with one volume.

## Requirements

- **FR-001** Without `DATABASE_URL` the data is in one SQLite file in the data directory.
  `postgres://…` chooses PostgreSQL, `sqlite:<path>` another file. The log says which
  database is used and where it is.
- **FR-002** Everything a person can do works on both databases with the same result:
  rights, history, undo, locks, live updates, order of lists, upper and lower case.
- **FR-003** The database tests run on both, and every statement of the program is checked
  against both.
- **FR-004** Where a program is started without settings on Windows, the defaults fit:
  - data in `%LOCALAPPDATA%\ActaTempus`, as a service in `%ProgramData%\ActaTempus`;
  - only this computer reaches it (`127.0.0.1`); the network is a choice;
  - signing in works over plain `http://`;
  - no demo data;
  - the time zone is the one of Windows. It is written down at the first start and stays,
    because the days in the tables hang on it.
- **FR-005** Settings are in a file `config.env` in the data directory. An environment
  variable wins over it.
- **FR-006** A second double click opens the browser and starts nothing twice. If another
  program has the port, the message says so and what to do.
- **FR-007** The service runs with rights of its own, not as administrator or `SYSTEM`. Other
  people on the computer cannot read the data directory of the service.
- **FR-008** A backup is a copy the program can open, made while it runs.
- **FR-009** The Windows program is built by CI on the Linux runner and attached to each
  release. It needs no runtime from Microsoft or anybody else.
- **FR-010** The package contains the licence and the notices of everything in it.
- **FR-011** Without `psql` there is a command that makes an account platform admin.

## Decisions

- **D1 SQLite and no PostgreSQL in the package.** Compared on 2026-12-26: the Windows
  binaries of EnterpriseDB (17.12: 386 MB, most of it pgAdmin), those of
  theseus-rs/postgresql-binaries (17.12.0: 49 MB; the crate `postgresql_embedded` 0.22 uses
  them), a build of our own with mingw-w64. The first two need the Visual C++ runtime, and
  all three mean a second server process with a password, a port, a service order and a
  dump and restore for every new major version. SQLite is a file. SQLite is in the public
  domain.
- **D2 PostgreSQL stays what it was.** Its tables and migrations do not change for this. Some
  statements do, so that one text serves both; the same tests run on both databases in CI,
  and the browser suite too.
- **D3 One process per SQLite file.** Several replicas need PostgreSQL. SQLite has one writer
  at a time, which takes the place of the locks between replicas.
- **D4 A window and no icon in the notification area.** The double click shows a window that
  names the address; closing it ends ActaTempus. An icon would need a library for windows
  and says no more.
- **D5 A plain program and no installer package.** The program installs itself as a service
  (`acta-tempus install`). An MSI is worth it when somebody has to distribute it.
- **D6 Not signed yet.** Windows warns when it opens a downloaded program without a known
  signature. The guide says so. A certificate has to be bought.

## Not part of it

- Moving an installation from SQLite to PostgreSQL: [specs/022](../022-move-to-postgres/spec.md).
- The link to the source code that the AGPL asks of whoever changes ActaTempus and offers
  it over a network.
- Packages for macOS, updates that install themselves.
