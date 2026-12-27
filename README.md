<p align="center"><img src="webui/static/logo.svg" width="96" alt=""></p>

<h1 align="center">ActaTempus</h1>

<p align="center">
  Time tracking, working time and leave for agencies and teams.<br>
  One program, on your own computer or your own server.
</p>

<p align="center">
  <a href="https://github.com/avrilogic/acta-tempus-server/releases/latest"><b>Download</b></a> ·
  <a href="#get-started">Get started</a> ·
  <a href="docu/README.md">Documentation</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

![The week in the calendar: entries by project, the small robot marks what an agent described](docu/img/calendar.webp)

Start the timer, or write down afterwards what you did. ActaTempus turns it into your
week, your team's hours per project and customer, your working time and what is left of
your leave. The data stays with you: in a file on one computer, or in your PostgreSQL.

|                                                                                                                                                                        |                                                                                                                                                               |
| ---------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| ![Today: the running timer, hours of the day, the week and the month](docu/img/today.webp) **Today.** The timer runs on: start on the desktop, stop on the phone.      | ![Team calendar with leave, public holidays and an open request](docu/img/leave.webp) **Leave.** Who is away when, and what is waiting for an answer.         |
| ![Reports: hours, billable share and entries per person](docu/img/reports.webp) **Reports.** Hours per person, project, customer and activity, with exports for Excel. | ![Projects by customer with spent hours and budget](docu/img/projects.webp) **Projects.** Budget and spent hours at a glance, documents and customers beside. |

<sub>People, customers and projects in the pictures are invented.</sub>

## What it does

- **Time tracking:** a timer per project, or entries by hand. In the calendar you drag
  them to where they belong.
- **Working time:** from the time entries or with a time clock, with target hours, balance and
  hints on breaks after the German Working Hours Act (ArbZG).
- **Leave and holidays:** requests and approvals, leave account with carry-over, team calendar,
  import of public holidays.
- **Projects and customers:** budgets, status, documents.
- **Reports:** by person, project, customer and activity; timesheets and project costs as Excel
  files.
- **Several organisations:** separate data, one account in many of them, a role in each.
- **Agents:** over MCP, Claude Code and others read a person's day, describe entries and, if
  allowed, book what is missing. Every entry they change is marked, and the change can be
  undone ([docu/agent-bridge.md](docu/agent-bridge.md)).
- **German and English:** everybody chooses their own language.

For Windows there is also a client,
[ActaTempus Desktop](https://github.com/avrilogic/acta-tempus-desktop): the timer in the
notification area, also offline, and a recorder that turns your day into blocks of time.

## Get started

| Where                    | How                                                                                                                                                                                            |
| ------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Windows**              | [Download the zip](https://github.com/avrilogic/acta-tempus-server/releases/latest), unpack it, double-click `acta-tempus.exe`. No Docker, no database server. [Guide](docu/deploy/windows.md) |
| **A server with Docker** | `ghcr.io/avrilogic/acta-tempus` in Compose, with PostgreSQL, and HTTPS through Caddy. [Guide](docu/deploy/docker.md)                                                                           |
| **Kubernetes**           | Helm chart for k3s, two pods side by side. [Guide](docu/deploy/k3s.md)                                                                                                                         |

A new installation is empty: create an account on `/register`. All settings:
[docu/docker.md](docu/docker.md).

**Just to try it,** with Docker, the data in a volume. Then open <http://localhost:3000>:

```bash
docker run -d --name acta-tempus -p 3000:3000 -v acta-tempus:/data \
  -e ORIGIN=http://localhost:3000 ghcr.io/avrilogic/acta-tempus
```

## Develop

A Rust program (axum, Connect RPC, sqlx) with a static SvelteKit app inside; data in PostgreSQL
or SQLite. Needs Docker, Rust and Node:

```bash
make run             # .env, packages, PostgreSQL, migrations, backend and web app → :5173
make help            # all targets
```

Without Make: [docu/development.md](docu/development.md#setup).

Logins of the demo data (development only):

| Role           | Email                    | Password      |
| -------------- | ------------------------ | ------------- |
| platform admin | `superadmin@example.com` | `superadmin`  |
| orgadmin       | `nora@example.com`       | `password123` |
| member         | `kai@example.com`        | `password123` |

`mira`, `lina` and `finn` are members as well.

## Where things are

| Directory  | Content                                       |
| ---------- | --------------------------------------------- |
| `backend/` | the program (Rust), one crate per area        |
| `webui/`   | the web app (SvelteKit) and the browser tests |
| `proto/`   | the API between them                          |
| `deploy/`  | Compose files, Helm chart                     |
| `docu/`    | [documentation](docu/README.md)               |
| `specs/`   | [feature specs](specs/README.md)              |

## Main commands

```bash
make check           # types and lints
make lint            # formatting (make format changes the files)
make test            # tests of the rules and the crates
make e2e             # Playwright against the built program
make gen             # code generated from proto/
make build           # the program with the web app inside
```

What they run, and how to add a page, a call or a migration:
[docu/development.md](docu/development.md).

## Licence

[Functional Source License 1.1 with Apache 2.0 as its future licence](LICENSE)
(FSL-1.1-ALv2). In short:

- You may run ActaTempus, read, change and pass on its source, at home and in a company, and be
  paid for helping others who use it under this licence.
- You may not offer it, or something made from it, to others as a commercial product or service
  that competes with ActaTempus.
- Two years after it was published, each version is under the Apache License 2.0 as well.

What counts is the text in [LICENSE](LICENSE). What was published before under the AGPL-3.0, the
releases up to 0.5.0 included, stays under it.
