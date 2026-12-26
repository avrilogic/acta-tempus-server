# ActaTempus on Windows

One program, `acta-tempus.exe`, for Windows 10, 11 and Server 2019 or newer (64 bit).
It needs no Docker and no database server: the data is in a file (SQLite). For many
people, or for several servers side by side, name a PostgreSQL database instead
([below](#with-postgresql)).

Take `acta-tempus-X.Y.Z-windows-x64.zip` from the release and unpack it. Beside it is
`….zip.sha256`; this command must print the same number:

```powershell
Get-FileHash .\acta-tempus-X.Y.Z-windows-x64.zip
```

> **Windows warns the first time** ("Windows protected your PC"), because the program is
> not signed. **More info → Run anyway.**

## For yourself: double click

Double-click `acta-tempus.exe`. A window opens, and the browser shows
<http://localhost:3000>. The first time it asks you to create an account: that is a
personal workspace of your own.

- Keep the window open. Closing it ends ActaTempus; a running timer goes on, because it
  counts from its start.
- A second double click opens the browser and starts nothing twice.
- Only this computer reaches the program.
- The data is in `%LOCALAPPDATA%\ActaTempus` (put that into the address bar of the
  Explorer).

To start it when you sign in: <kbd>Win</kbd>+<kbd>R</kbd>, `shell:startup`, and put a
shortcut to `acta-tempus.exe` there.

## As a service

The service runs from the start of the computer, with nobody signed in. Open
**Terminal** as administrator (right click in the start menu), change to the unpacked
folder:

```powershell
.\acta-tempus.exe install
```

It copies the program to `%ProgramFiles%\ActaTempus`, creates the service
**ActaTempus**, starts it and adds **ActaTempus** to the start menu. The unpacked
folder can go.

| Option      | What it does                                                                                                                    |
| ----------- | ------------------------------------------------------------------------------------------------------------------------------- |
| `--port 80` | another port than 3000                                                                                                          |
| `--network` | others in the local network reach it, too: `http://<name of this computer>:3000`. Adds a firewall rule, not for public networks |

The service has an account of its own (`NT SERVICE\ActaTempus`) without the rights of an
administrator. Its data is in `%ProgramData%\ActaTempus`; only the service and
administrators can read it.

Both options stay for later calls of `install`. To close the network again, write
`HOST=localhost` into `config.env` ([Settings](#settings)) and call `install` once more.

> **Over `http://` everybody in the same network can read passwords and entries on their
> way.** Use `--network` only in a network you trust. For anything else put a proxy with
> HTTPS in front (Caddy and IIS run on Windows) and set `ORIGIN=https://…`
> ([Settings](#settings)); then the service needs no `--network`.

### Several people

Somebody has to be platform admin to create organisations. Register an account, then in
the terminal of the administrator:

```powershell
& "$env:ProgramFiles\ActaTempus\acta-tempus.exe" admin me@example.com
```

Reload the page: the sidebar now has **Plattform**. How to go on:
[docker.md, step 5](docker.md#5-create-the-first-accounts). Under **Plattform →
Einstellungen** you also decide whether anybody may register or only people with an
invitation.

### From the double click to the service

End ActaTempus (close the window), then, in the terminal of the administrator and with
the folder the first command prints:

```powershell
.\acta-tempus.exe backup C:\Transfer
```

```powershell
.\acta-tempus.exe install
```

```powershell
Stop-Service ActaTempus
```

```powershell
& "$env:ProgramFiles\ActaTempus\acta-tempus.exe" restore C:\Transfer\acta-tempus-2026-12-26-120000
```

```powershell
Start-Service ActaTempus
```

## Update

Unpack the new version. Double click: end the old one, start the new one. Service: run
`install` again from the new folder; port, network and data stay as they are.

A new version may change the tables. Before it does, it copies the database to
`backups\before-update-….db`; the last three of these stay. To go back to the old
version, bring that copy back, because an old program refuses newer tables.

## Backup

- **By itself:** a copy of the database every day, `backups\day-….db` beside the data;
  seven days stay. It is on the same disk and has no documents in it, so it helps against
  a mistake, not against a broken disk.
- **Everything,** to another disk, also while ActaTempus runs:

  ```powershell
  & "$env:ProgramFiles\ActaTempus\acta-tempus.exe" backup E:\Backup
  ```

  That makes a folder `acta-tempus-<date>-<time>` with the database, the uploads and the
  time zone. For every night, put the command into the Task Scheduler, to run as
  `SYSTEM`. Old folders you delete yourself.

- **Bring it back:** end ActaTempus (`Stop-Service ActaTempus`), then
  `acta-tempus.exe restore <folder>`. What was there before is moved to
  `backups\replaced-…`, not deleted.

Use the program in `%ProgramFiles%\ActaTempus` for the data of the service, any other
copy for your own.

## Remove

```powershell
& "$env:ProgramFiles\ActaTempus\acta-tempus.exe" uninstall
```

in the terminal of the administrator removes service, program, firewall rule and start
menu entry. **The data stays** in `%ProgramData%\ActaTempus`; a later `install` finds it
again. Delete the folder when you no longer need it. Without the service it is enough to
delete the program, and `%LOCALAPPDATA%\ActaTempus` for the data.

## Settings

In `config.env` beside the data, one `NAME=value` per line, read at the start. The names
are those of [docker.md](../docker.md#configuration). Useful here:

| Setting        | Default                   |                                                                                  |
| -------------- | ------------------------- | -------------------------------------------------------------------------------- |
| `PORT`         | `3000`                    | for the double click; for the service use `install --port`                       |
| `ORIGIN`       | –                         | the public address behind a proxy, e.g. `https://zeit.example.com`               |
| `TZ`           | the zone of Windows       | written down at the first start. Never change it: the days hang on it            |
| `DATABASE_URL` | a file beside the data    | `postgres://…` for a PostgreSQL server                                           |
| `STORAGE_PATH` | `uploads` beside the data | uploaded documents                                                               |
| `MCP_HOSTS`    | `localhost,127.0.0.1`     | names under which agents on other computers reach it, e.g. `localhost,office-pc` |

After a change: close and open the window, or `Restart-Service ActaTempus`.

### With PostgreSQL

```ini
DATABASE_URL=postgres://user:password@db-host:5432/acta_tempus
MIGRATE_ON_START=1
```

The database must exist and be empty; ActaTempus creates its tables. Back up with
`pg_dump`: `backup` and the daily copies are only for the file.

### From the file to PostgreSQL

`move-to` copies everything from the file into an empty PostgreSQL database: people with
their passwords, organisations, entries with their history, leave, API keys, reports.
Nobody has to sign in again.

1. On the PostgreSQL server create a user and an empty database of its own. No ActaTempus
   may have run on it before.

   ```sql
   create user acta password 'password';
   create database acta_tempus owner acta;
   ```

2. End ActaTempus: close the window, or for the service, in the terminal of the
   administrator:

   ```powershell
   Stop-Service ActaTempus
   ```

3. Move, for the service with the program in `%ProgramFiles%\ActaTempus`, for your own data
   with any other copy. Write special characters in the password as `%40` for `@`, `%2F`
   for `/`.

   ```powershell
   & "$env:ProgramFiles\ActaTempus\acta-tempus.exe" move-to postgres://acta:password@db-host:5432/acta_tempus
   ```

   It counts the rows of every table afterwards. If anything goes wrong, nothing is moved,
   and the message says why.

4. Write the two lines [above](#with-postgresql) into `config.env` and leave `TZ` as it is.
   Without them ActaTempus goes on with the file.
5. Start ActaTempus (`Start-Service ActaTempus`).

The file stays as it was; delete it when you no longer need it. **Uploaded documents are not
in the database** and stay in `uploads`. If ActaTempus moves to another computer as well,
copy this folder (there `STORAGE_PATH`) and set the same `TZ` as in `config.env`: the days
hang on it.

## When something is wrong

| What you see                                | What to do                                                                                        |
| ------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| "Another program uses port 3000 already"    | `PORT=3100` in `config.env`, or `install --port 3100`                                             |
| "This needs the rights of an administrator" | `install` and `uninstall` need a terminal opened with **Run as administrator**                    |
| "The service does not start"                | the newest file in `%ProgramData%\ActaTempus\logs` says why                                       |
| Others do not reach it                      | installed with `--network`? Is the network of this computer "private" in the settings of Windows? |
| `move-to`: "The target is not empty"        | an ActaTempus ran on this database, and that already writes a row. Take a new one                 |
| Signing in leads back to the sign-in page   | `ORIGIN=https://…` is set, but the page was opened with `http://`                                 |

Logs are in `logs` beside the data, one file per day, 14 days.

## Without the package

`cargo build --release` on Windows or `.gitea/workflows/windows.yml` on Linux make the same
program; the web app must be built first (`npm run build:embed` in `webui/`).
