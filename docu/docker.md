# Docker image

> **Step by step:** [deploy/docker.md](deploy/docker.md) (one host, Compose,
> HTTPS) and [deploy/k3s.md](deploy/k3s.md). This page is the reference for the
> image, the registry and the settings.

The image holds one program, `/acta-tempus`, with the web app and the migrations
inside. It has no shell and no package manager (distroless) and runs as user
1000:1000. With PostgreSQL the container itself keeps nothing except the
uploads in the volume `/data`, unless they go to S3. Without `DATABASE_URL` the data is
in the volume as well, in an SQLite file: enough for one container, not for two.

| Command       | What it does                                                                         |
| ------------- | ------------------------------------------------------------------------------------ |
| `serve`       | the default: runs ActaTempus on port 3000                                            |
| `migrate`     | applies the missing migrations and ends                                              |
| `healthcheck` | asks `/readyz` of the running program; the image's health check                      |
| `admin`       | `admin me@example.com` makes an account platform admin                               |
| `backup`      | with SQLite: copies database and uploads, while it runs                              |
| `restore`     | with SQLite: brings such a copy back                                                 |
| `move-to`     | with SQLite: copies everything into PostgreSQL ([below](#from-sqlite-to-postgresql)) |

On Windows without Docker: [deploy/windows.md](deploy/windows.md).

## Published image

Every release from 0.5.0 on is at **`ghcr.io/avrilogic/acta-tempus`**, for everybody and without
an account, with the tags `1.2.3`, `1.2`, `1` and `latest` below.

### Where it comes from

`.gitea/workflows/image.yml` builds on every push to `main` and on every tag
`v*`, and pushes the result to the container registry you name:

| Tag                    | When                                           |
| ---------------------- | ---------------------------------------------- |
| `sha-<short>`          | every build on `main` — immutable, one commit  |
| `edge`                 | latest state of `main`                         |
| `1.2.3`                | Git tag `v1.2.3`                               |
| `1.2` / `1` / `latest` | move along — but only for a **stable** version |

`latest` is the newest **release**, not `main`: that is what someone installing a
tool expects. A pre-release (`v2.0.0-rc.1`) gets only its exact tag, so that
nobody on `:2` suddenly runs a release candidate. Pull requests build the image
without publishing it. Only `linux/amd64` is built.

### Credentials

The registry login uses two repository secrets (Settings → Actions → Secrets):

| Secret           | Content                    |
| ---------------- | -------------------------- |
| `REGISTRY_USER`  | Gitea user                 |
| `REGISTRY_TOKEN` | token with `write:package` |

The automatically provided `secrets.GITEA_TOKEN` is not enough: it is limited to
the repository API, and the registry rejects it with `unauthorized`.

### Settings of the workflows

Repository variables (Settings → Actions → Variables):

| Variable        | Content                                                                                      |
| --------------- | -------------------------------------------------------------------------------------------- |
| `REGISTRY`      | required: host of the registry, e.g. `registry.example.com`; the owner's name comes after it |
| `IMAGE_NAME`    | default `acta-tempus`                                                                        |
| `EXTRA_CA_CERT` | PEM of a CA, for a Gitea whose certificate comes from a CA of its own (releases)             |
| `GH_IMAGE`      | `ghcr.io/<owner>/<image>`: a release's image goes there as well ([release.md](release.md))   |

In Gitea a package does not inherit the visibility of the repository: link it to
the repository under user → _Packages_ → _Settings_. Whoever pulls a private one logs
in with a token that has `read:package`.

### How CI builds it

The job runs on the runner's default label and not on `docker`: that one maps to
`docker:dind`, where every step fails with exit 127. The runner passes a Docker
socket into the job; give it a Docker daemon of its own, not the one that runs
deployments, and clean that regularly. The job brings its own Docker CLI and the buildx
plugin, because without BuildKit every failed build leaves a container behind.

If the registry's certificate comes from a CA of its own, the CI daemon has to trust it
(`/etc/docker/certs.d/<registry>/ca.crt`).

## Local build

```bash
make docker      # builds the image, starts it with PostgreSQL → http://localhost:3000
make cluster     # two app containers behind a proxy → http://localhost:3100
```

`make cluster` is the local stand-in for Kubernetes: two containers with their own
database `acta_tempus_cluster`, uploads in an S3 store (RustFS) and a proxy that
switches with every request (`X-Served-By` names the container that answered).
Bugs caused by state in the process show up at once.

Without Compose:

```bash
docker run -d --name acta-tempus \
  -p 3000:3000 \
  -v acta-tempus-data:/data \
  -e DATABASE_URL=postgres://user:pass@db-host:5432/acta_tempus \
  -e ORIGIN=http://localhost:3000 \
  -e MIGRATE_ON_START=1 \
  ghcr.io/avrilogic/acta-tempus:latest
```

For an image of your own: `docker build -t acta-tempus:latest .` and that name at the end.
`--build-arg APP_VERSION=…` sets the version the app reports.

## How it runs

- **Migrations:** with `MIGRATE_ON_START=1` the program applies them before it
  serves; an advisory lock lets containers that start together wait for each
  other. Kubernetes leaves it off and runs `migrate` in an init container.
- **Start:** an invalid configuration ends the program with a list of everything
  that is wrong. A database that does not answer does not: `/readyz` reports it.
- **Probes:** `/healthz` says that the process is alive and checks nothing.
  `/readyz` answers 503 while the database does not answer
  (`{"status":"unready","db":"down"}`) or the program is stopping
  (`{"status":"draining"}`).
- **Stop:** after SIGTERM open requests get 20 seconds; live streams end at once,
  and the browsers reconnect.
- **Demo data:** in production an empty database stays empty, unless
  `ALLOW_DEMO_SEED=1`.
- **Log:** on stderr. `RUST_LOG` changes what it says, e.g. `RUST_LOG=debug`
  (default `info`).

## Configuration

Everything is set with environment variables, or in a file `config.env` in the data
directory (`backend/crates/platform/src/config.rs`); a variable wins. On Windows some
defaults differ ([deploy/windows.md](deploy/windows.md#settings)).

| Variable                                              | Default                         | Description                                                                                                                                |
| ----------------------------------------------------- | ------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| `DATABASE_URL`                                        | –                               | `postgres://…`, or `sqlite:<file>` for a single process; without it `acta-tempus.db` in `DATA_DIR`                                         |
| `DATABASE_POOL_MAX`                                   | `10`                            | connections per replica                                                                                                                    |
| `MIGRATE_ON_START`                                    | `0`, with SQLite `1`            | `1`: apply migrations before serving (one replica)                                                                                         |
| `TZ`                                                  | `Europe/Berlin`                 | day boundaries and cron slots; the same for every replica, unchanged once there is data                                                    |
| `ORIGIN`                                              | –                               | public URL, e.g. `https://zeit.example.com`; leave unset to serve several domains (see below)                                              |
| `TRUSTED_ORIGINS`                                     | –                               | further origins that may write, comma-separated, e.g. the HTTPS proxy in front of a dev server                                             |
| `COOKIE_SECURE`                                       | from `ORIGIN`                   | on for an `https://` origin; without `ORIGIN` on in production                                                                             |
| `HOST`, `PORT`                                        | `0.0.0.0`, `3000`               | bind address and HTTP port                                                                                                                 |
| `STORAGE_DRIVER`                                      | `fs`                            | `fs` (directory) or `s3`                                                                                                                   |
| `STORAGE_PATH`                                        | `$DATA_DIR/uploads`             | directory for `fs`; shared by all replicas                                                                                                 |
| `DATA_DIR`                                            | `/data`                         | base of `STORAGE_PATH`; SQLite file, backups and `config.env`                                                                              |
| `S3_ENDPOINT`                                         | AWS for `S3_REGION`             | e.g. `http://rustfs:9000`                                                                                                                  |
| `S3_REGION`                                           | `us-east-1`                     |                                                                                                                                            |
| `S3_BUCKET`                                           | –                               | required with `s3`; the bucket must exist                                                                                                  |
| `S3_ACCESS_KEY_ID`, `S3_SECRET_ACCESS_KEY`            | –                               | required with `s3`                                                                                                                         |
| `S3_FORCE_PATH_STYLE`                                 | `true` with endpoint            | self-hosted stores need path-style URLs                                                                                                    |
| `S3_PREFIX`                                           | –                               | key prefix when installations share a bucket                                                                                               |
| `ADDRESS_HEADER`, `XFF_DEPTH`                         | –, `1`                          | header a proxy puts the client address in, e.g. `x-forwarded-for`, and how many proxies wrote to it; wrong API keys then count per address |
| `MCP_HOSTS`                                           | `localhost`, `127.0.0.1`, `::1` | host names `/mcp` answers on, comma-separated ([agent-bridge.md](agent-bridge.md))                                                         |
| `SITE_HOSTS`                                          | –                               | host names with the app at `app.<host>` and the organisations at `<slug>.<host>` ([below](#one-domain-for-the-app-and-the-organisations))  |
| `MCP_ORIGINS`                                         | –                               | browser origins that may call `/mcp`; agents send none                                                                                     |
| `MCP_REQUESTS_PER_MINUTE`                             | `120`                           | calls per API key and minute                                                                                                               |
| `MCP_WRITES_PER_DAY`                                  | `500`                           | writes per API key and 24 hours                                                                                                            |
| `MCP_REPORTS_PER_DAY`                                 | `20`                            | reports (`report_issue`) per API key and 24 hours                                                                                          |
| `POSTGATE_URL`, `POSTGATE_KEY`                        | –                               | optional postgate for reports, e.g. `http://postgate:8790`, and the tool's API key there (`pgk_…`, secret)                                 |
| `SMTP_HOST`, `SMTP_PORT`                              | –, by `SMTP_TLS`                | mail server for codes and news ([below](#mail-and-seats))                                                                                  |
| `SMTP_USER`, `SMTP_PASSWORD`                          | –                               | sign-in at the mail server (secret)                                                                                                        |
| `SMTP_TLS`                                            | `starttls`                      | `starttls` (587), `tls` (465) or `off` (25, only for a server on the same machine or network)                                              |
| `MAIL_FROM`                                           | `SMTP_USER`                     | sender, e.g. `ActaTempus <no-reply@example.com>`                                                                                           |
| `SEATS_URL`                                           | –                               | page where the seats of an organisation are managed; `{org}` and `{slug}` are filled in ([below](#mail-and-seats))                         |
| `IMPRINT_URL`, `PRIVACY_URL`                          | –                               | imprint and privacy statement of whoever runs this, linked before the sign-in and in the user menu                                         |
| `SEATS_KEY`                                           | –                               | secret shared with that page, at least 32 characters, so that it can set the seats ([seats.md](seats.md))                                  |
| `OIDC_ISSUER`, `OIDC_CLIENT_ID`, `OIDC_CLIENT_SECRET` | –                               | OpenID Connect provider everybody can sign in with, e.g. `https://id.example.com`; needs `ORIGIN` ([providers.md](providers.md))           |
| `OIDC_LABEL`                                          | host of the issuer              | its name on the button                                                                                                                     |
| `SECRET_KEY`                                          | –                               | secret of at least 32 characters; with it organisations can set up a provider of their own ([providers.md](providers.md))                  |
| `SSL_CERT_DIR`                                        | the system's                    | directories with CAs for outgoing https, a list; for an internal CA mount it and set e.g. `/etc/ssl/certs:/ca`                             |
| `SSL_CERT_FILE`                                       | the system's                    | the same as one file with all CAs                                                                                                          |
| `ALLOW_DEMO_SEED`                                     | `0`                             | `1`: demo organisation in an empty database, also in production                                                                            |
| `RUST_LOG`                                            | `info`                          | what the log says                                                                                                                          |

The image sets `NODE_ENV=production` (it switches off the demo data and turns on
secure cookies) and `APP_VERSION`; leave both. The largest upload is a setting of
the platform (`/admin/settings`, at most 100 MB per file), not a variable; a proxy
in front must let that much through.

**`ORIGIN`.** Writing calls that name another origin are refused with
`Cross-site request forbidden`. With `ORIGIN` set, only that address counts (and
`TRUSTED_ORIGINS`). Without it, the `Origin` of a call must match the host it was
sent to. That is enough behind a proxy that passes `Host` through unchanged, and
one instance can then serve several domains. Set `ORIGIN` when the proxy
rewrites `Host`, or when the app runs over plain HTTP: without it the cookie is
`Secure` and the browser does not send it.

### Mail and seats

With `SMTP_HOST` ActaTempus sends codes, which confirm the address of a sign-up and replace
a forgotten password, and news to whoever wants it by mail ([mail.md](mail.md)). Set `ORIGIN`
as well, or the mails have no links. Without `SMTP_HOST` a sign-up opens the account at
once, a forgotten password is replaced by an org admin, and news stands in the app only.

How many people an organisation can have is a setting of the platform
(`/admin/settings`, 0 = unlimited, the default); a single organisation can have a number
of its own (`/admin/organizations`). Members and open e-mail invitations count. A lower
number removes nobody. With `SEATS_URL` org admins get a link „Plätze verwalten“ on
`/settings/users`, for an operator who gives out seats somewhere else, e.g.
`https://example.com/seats?org={org}`. With `SEATS_KEY` that page can also set the number
itself ([seats.md](seats.md)). ActaTempus itself knows no prices and no payments
([specs/023](../specs/023-organizations-sign-up/spec.md)).

### One domain for the app and the organisations

With `SITE_HOSTS=example.com` the app is at `app.example.com`, and every organisation
has `<slug>.example.com` ([below](#addresses-of-organisations)). `example.com` leads to
the same address of the app; calls and `/mcp` answer on both. A proxy can put a website
of your own on `example.com`: it passes `/mcp`, `/api/` and `/acta.` on to ActaTempus and
answers the rest. It needs DNS, a certificate and the proxy for `app.example.com` too,
and `ORIGIN` unset or `https://app.example.com`. Whoever was signed in signs in once
more, because the cookie belongs to one host.

### Addresses of organisations

Every organisation has an address where its people sign in and land in it:
`/enter/<slug>`, with `?to=<path>` for a certain page. It shows the name and the logo of a
team before the sign-in. Nothing has to be set for it. With `SITE_HOSTS=example.com`
the address is `<slug>.example.com`, so that setting also needs DNS, a certificate and the
proxy for `*.example.com`; names such as `www` and `mail` are given to no organisation.
_Einstellungen_ shows the address ([specs/020](../specs/020-organization-sign-in/spec.md)).

## From SQLite to PostgreSQL

A container without `DATABASE_URL` keeps its data in the volume. `move-to` copies all of it
into an empty PostgreSQL database, on which no ActaTempus has run yet:

```bash
docker stop acta-tempus
docker run --rm -v acta-tempus-data:/data acta-tempus:latest \
  move-to postgres://user:pass@db-host:5432/acta_tempus
```

- All or nothing: it compares the number of rows of every table before it ends. The file
  stays as it was.
- It refuses while a container still has the file open, a database that has data or other
  tables, and a file of another version (`migrate` brings that up to date).
- Special characters in the password: `%40` for `@`, `%2F` for `/`.

Then start the container with `DATABASE_URL`, `MIGRATE_ON_START=1`, the same volume and
the same `TZ`: the days hang on it. Without `DATABASE_URL` it goes on with the file. The
uploads do not move, they stay in `/data/uploads`; for another host copy them there, for S3
into the bucket with the same paths. On Windows:
[deploy/windows.md](deploy/windows.md#from-the-file-to-postgresql).

## Backing up

A backup is the database plus the uploads. With SQLite `backup <folder>` writes both,
and every day a copy of the database goes to `backups` in the data directory. With
PostgreSQL:

```bash
docker compose exec -T postgres pg_dump -U acta -Fc acta_tempus > acta_tempus.dump
docker run --rm -v actatempus_acta-tempus-data:/data:ro -v "$PWD":/backup busybox \
  tar czf /backup/uploads.tgz -C /data .
```

The names are those of `docker-compose.yml` in this repository
(`docker volume ls` shows the project prefix); the ones of a server are in
[deploy/docker.md](deploy/docker.md#back-up).
