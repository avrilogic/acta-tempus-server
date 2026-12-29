# Deploy with Docker

Runs ActaTempus on one Linux host with Docker Compose: the app, PostgreSQL and
Caddy for HTTPS. Allow about 15 minutes. For several app instances and updates
without downtime, use [k3s](k3s.md).

```
            browser
               │  :443 (HTTPS), :80 (redirect)
         ┌─────▼─────┐
         │   Caddy   │  certificate from Let's Encrypt
         └─────┬─────┘
               │  :3000
         ┌─────▼─────┐
         │    app    │── volume "uploads" (/data)
         └─────┬─────┘
         ┌─────▼─────┐
         │ PostgreSQL│── volume "pg-data"
         └───────────┘
```

Everything lives in [`deploy/docker/`](../../deploy/docker): `compose.yml`,
`Caddyfile` and `.env.example`.

## Requirements

- A Linux host with Docker Engine and the Compose plugin (`docker compose version`
  prints v2.x). 1 vCPU and 1 GB RAM are enough for a small team.
- For HTTPS from Let's Encrypt: a DNS name pointing at the host, and ports 80 and
  443 reachable from the internet. Without that, see [Variants](#variants)
  (internal certificate or plain HTTP).

## 1. Get the deployment files

On the host:

```sh
sudo mkdir -p /opt/acta-tempus && cd /opt/acta-tempus
sudo curl -fsSL --remote-name-all \
  https://raw.githubusercontent.com/avrilogic/acta-tempus-server/main/deploy/docker/{compose.yml,Caddyfile,.env.example}
sudo cp .env.example .env && sudo chmod 600 .env
```

## 2. Choose the image

Nothing to build: Compose fetches `ghcr.io/avrilogic/acta-tempus`, without an account. It is
there for every [release](https://github.com/avrilogic/acta-tempus-server/releases) from
0.5.0 on, for `linux/amd64`. Set `TAG` in the next step to its version, without the `v`.

**From your own registry:** set `IMAGE=registry.example.com/you/acta-tempus` as well, and log
in once if it is private: `docker login registry.example.com`.

**Built by yourself,** for a change of your own or another processor:

```sh
git clone https://github.com/avrilogic/acta-tempus-server.git && cd acta-tempus-server
docker build --build-arg APP_VERSION=$(git rev-parse --short HEAD) \
  -t acta-tempus:$(git rev-parse --short HEAD) .
```

Then set `IMAGE=acta-tempus` and `TAG=<that commit>`.

## 3. Configure `.env`

| Setting             | Example                          | Notes                                                                   |
| ------------------- | -------------------------------- | ----------------------------------------------------------------------- |
| `ORIGIN`            | `https://zeit.example.com`       | Exactly the URL in the browser's address bar: scheme, host and any port |
| `TAG`               | `1.2.3`                          | Pin a version; `docker compose up` refuses to start without it          |
| `POSTGRES_PASSWORD` | output of `openssl rand -hex 24` | Hex keeps it safe inside the database URL                               |
| `TZ`                | `Europe/Berlin`                  | Day boundaries and holiday sync; do not change it once there is data    |

Every other setting from the [configuration table](../docker.md#configuration)
can go into `.env` as well, for example `STORAGE_DRIVER=s3`.

## 4. Start

```sh
docker compose up -d
docker compose ps
```

The app applies the database migrations, then starts; after a few seconds it
reports `healthy`. Check:

```sh
docker compose logs app        # "listening address=0.0.0.0:3000"
curl https://zeit.example.com/readyz
# {"status":"ready","db":"up"}
```

Caddy fetches the certificate on the first request; `docker compose logs caddy`
shows it.

## 5. Create the first accounts

A new installation has no accounts and no demo data.

1. Open `https://zeit.example.com/register` and create your account. It starts as
   a personal workspace, which is all a single user needs.
2. **For a team** someone has to be platform admin. Register an account for that
   (for example `admin@example.com`) and promote it:

   ```sh
   docker compose exec postgres psql -U acta -d acta_tempus -c \
     "UPDATE users SET is_superadmin = true WHERE email = 'admin@example.com'"
   ```

3. Reload the page as that account: the sidebar now has the section **Plattform**.
   Under **Organisationen** create the team; under **Nutzer** create its first org
   admin (role `orgadmin`, pick the organisation). The org admin adds everyone
   else under **Einstellungen → Mitglieder**.
4. The admin account still has its own personal workspace. If it is only there to
   administer, delete that workspace under **Organisationen**; the account then
   sees the platform's pages only.

## Operating

### Update

Take a [backup](#back-up), set the new `TAG` in `.env`, then:

```sh
docker compose pull app      # skip for a locally built image
docker compose up -d
docker compose logs -f app   # until "listening"
```

The app is unreachable for a few seconds while the container is replaced. Open
pages load the new version with their next navigation.

### Update from 0.3

The app is now one program without Node, and Valkey is gone. The database is taken
over at the first start.

1. Take a backup.
2. Get `compose.yml` and `Caddyfile` again (step 1). Your `.env` stays; delete
   `REDIS_URL`, `SHUTDOWN_TIMEOUT` and `BODY_SIZE_LIMIT` if they are in it, they
   have no meaning any more. An internal CA goes in through `SSL_CERT_DIR` instead
   of `NODE_EXTRA_CA_CERTS` (see _Reports to postgate_ below).
3. Set the new `TAG`, then:

   ```sh
   docker compose pull app
   docker compose up -d --remove-orphans   # also removes the Valkey container
   docker compose logs app                 # "took over the list of applied migrations"
   ```

Volumes stay as they are, and nobody has to sign in again. A page that is still
open from 0.3 cannot talk to the new version; it loads anew with its next
navigation, or when it is reloaded.

### Roll back

Set the previous `TAG` and run `docker compose up -d`. The database stays on the
newer schema; migrations are written so that the previous release still works with
it. If it does not, restore the backup taken before the update. Going back to 0.3
needs its `compose.yml` as well, and everybody signs in once more.

### Back up

```sh
cd /opt/acta-tempus
docker compose exec -T postgres pg_dump -U acta -Fc acta_tempus > acta-tempus-$(date +%F).dump
docker run --rm -v acta-tempus_uploads:/data:ro -v "$PWD":/backup busybox \
  tar czf /backup/uploads-$(date +%F).tgz -C /data .
```

Copy both files off the host. A nightly cron entry for the two commands is enough
for most setups. With `STORAGE_DRIVER=s3` the uploads live in the bucket; back
that up instead.

### Restore

```sh
docker compose stop app
docker compose exec -T postgres pg_restore -U acta -d acta_tempus --clean --if-exists --no-owner \
  < acta-tempus-2026-10-04.dump
docker run --rm -v acta-tempus_uploads:/data -v "$PWD":/backup busybox \
  tar xzf /backup/uploads-2026-10-04.tgz -C /data
docker compose start app
```

### Logs and status

```sh
docker compose ps
docker compose logs --since 1h app
docker compose exec postgres psql -U acta -d acta_tempus   # SQL shell
```

The app's image has no shell: `docker compose exec app sh` does not work.

## Variants

**Internal host name without public DNS** (e.g. `zeit.lan`): Let's Encrypt cannot
reach it. In the `Caddyfile` enable one line:

- `tls internal`: Caddy signs with its own CA. Install its root certificate on
  every device:
  `docker compose cp caddy:/data/caddy/pki/authorities/local/root.crt .`
- `tls /certs/cert.pem /certs/key.pem`: your own certificate (e.g. from a home
  CA); mount the files with `- ./certs:/certs:ro` under `caddy.volumes` in
  `compose.yml`.

**Plain HTTP** in a trusted network: `ORIGIN=http://zeit.lan`. Caddy then serves
port 80 only, and the session cookie drops the `Secure` flag on its own (it
follows the scheme of `ORIGIN`).

**Your own reverse proxy** (Traefik, nginx, an existing Caddy): remove
`COMPOSE_PROFILES=caddy` from `.env`, set `APP_BIND` to the address the proxy
reaches (default `127.0.0.1:3000`) and point the proxy at it. `ORIGIN` stays the
public URL. The proxy must

- not buffer the live events, a long answer of
  `/acta.entries.v1.LiveService/Events` (nginx: `proxy_buffering off;`),
- let uploads through, up to 100 MB if the platform allows that much (nginx:
  `client_max_body_size 110m;`),
- cut off clients that open a connection and then send nothing or next to
  nothing. nginx, Caddy and Traefik do; ActaTempus itself has no such limit.

**Uploads in S3** (RustFS, Garage, MinIO, AWS): add to `.env`

```sh
STORAGE_DRIVER=s3
S3_ENDPOINT=https://s3.example.com
S3_BUCKET=acta-tempus
S3_ACCESS_KEY_ID=…
S3_SECRET_ACCESS_KEY=…
```

The bucket must exist. Switching an installation that already has uploads does not
move them: copy the contents of `/data/uploads` into the bucket first, keeping the
paths (`documents/…`, `screenshots/…`, `logos/…`, `reports/…`).

**AI agents (MCP service):** agents such as Claude Code read and write a person's
entries through `/mcp` with a personal API key. Add to `.env`

```sh
MCP_HOSTS=zeit.example.com     # the host name of ORIGIN
ADDRESS_HEADER=x-forwarded-for # Caddy sends the client address
XFF_DEPTH=1
```

then switch it on under Plattform → Einstellungen, "MCP-Dienst für Agenten". Team
organisations also need "Agent-Zugriff" under Einstellungen; people create keys
under Profil → API-Schlüssel, which shows the setup lines. While the switch is
off, `/mcp` answers 404. More: [agent-bridge.md](../agent-bridge.md).

**Reports to postgate:** with "Meldungen an die Entwickler" switched on under
Plattform → Einstellungen, agents and people can send short reports; platform
admins read them under Plattform → Meldungen. To send them to postgate as well (a
person checks them there for personal data and forwards them to Gitea), add to
`.env`

```sh
POSTGATE_URL=http://postgate:8790   # on the same Docker network; or https://…
POSTGATE_KEY=pgk_…                  # postgate: Tools → ActaTempus → Create key
```

A postgate behind an internal CA over https: put the CA's `.pem` file into a
directory, mount it with `- ./ca:/ca:ro` under `app.volumes` in `compose.yml`, and
add `SSL_CERT_DIR=/etc/ssl/certs:/ca` to `.env`.

**Mail:** with a mail server, sign-ups are confirmed with a code, people replace a
forgotten password themselves, and news comes by mail to whoever wants it. Add to `.env`

```sh
SMTP_HOST=mail.example.com
SMTP_USER=no-reply@example.com
SMTP_PASSWORD=…
```

Port, encryption and sender: [docker.md](../docker.md#mail-and-seats).

**Signing in with a provider** (OpenID Connect): settings and steps are in
[providers.md](../providers.md).

## Troubleshooting

| Symptom                                                                           | Cause and fix                                                                                                                                                            |
| --------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `docker compose up` stops with `required variable TAG is missing a value`         | `TAG`, `ORIGIN` or `POSTGRES_PASSWORD` is empty in `.env`.                                                                                                               |
| Signing in fails; calls answer 403 `Cross-site request forbidden`                 | `ORIGIN` differs from the address in the browser (scheme, host, port).                                                                                                   |
| Signing in succeeds, then you are back at the sign-in page                        | Secure cookie over plain HTTP: `COOKIE_SECURE=true` is set while `ORIGIN` is `http://…`. Remove it.                                                                      |
| The app restarts with `Invalid configuration:` and a list                         | Exactly those settings are wrong, e.g. an unknown `TZ` or `STORAGE_DRIVER=s3` without a bucket.                                                                          |
| The app logs `database not reachable yet` with a reason, then ends after a minute | PostgreSQL does not answer: `docker compose logs postgres`.                                                                                                              |
| The reason is `password authentication failed`                                    | `POSTGRES_PASSWORD` was changed after the first start. PostgreSQL keeps the old password; set it back, or change it in the database with `ALTER USER acta PASSWORD '…'`. |
| Caddy logs certificate errors                                                     | DNS does not point at the host, or ports 80/443 are blocked. For internal names use `tls internal`.                                                                      |
| The timer does not follow on a second device                                      | A proxy in front buffers the live events (see _Your own reverse proxy_).                                                                                                 |

The guide was gone through step by step on 2026-10-04 with release 0.1 (first
start, team, live events through Caddy, update, backup and restore, plain HTTP);
not yet again with the version without Node.
