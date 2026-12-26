# ActaTempus

Time tracking for agencies and teams: one program in Rust with a SvelteKit app
inside. Alone on a computer it keeps its data in a file; with PostgreSQL it runs as one
or several stateless instances (Docker or Kubernetes).

## Features

- **Time tracking** — manual entries and a timer per project; the running timer
  follows on every device (start on the desktop, stop on the phone)
- **Working time** — from the time entries or a Stempeluhr, target hours and balance
- **Leave and holidays** — requests, leave account, team calendar, holiday import
- **Projects and customers** — budgets, documents, status
- **Reports** — time accounts, cost exports
- **Several organisations** — separate data, one account in many of them, roles
  `orgadmin`, `member`, `solo` and platform admins
- **Agents** — an MCP service lets Claude Code and others read and describe a
  person's entries ([docu/agent-bridge.md](docu/agent-bridge.md))

The UI is German by default, English is available.

## Quick start

**On Windows,** without Docker: take the zip from the
[releases](https://code.jeanavril.com/jean/acta-tempus-server/releases), unpack it,
double-click, or install it as a service
([docu/deploy/windows.md](docu/deploy/windows.md)).

**Operate:** step-by-step guides for [Docker Compose](docu/deploy/docker.md) (one
host, HTTPS with Caddy) and [k3s](docu/deploy/k3s.md) (Helm chart with two pods).
Image, registry and all settings: [docu/docker.md](docu/docker.md).

**Try it locally** (needs Docker):

```bash
make docker          # builds the image → http://localhost:3000
```

An installation in production mode starts empty: create an account on `/register`.

**Develop** (needs Docker, Rust and Node):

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

[GNU Affero General Public License, version 3](LICENSE).
