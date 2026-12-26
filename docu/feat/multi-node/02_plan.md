# Multi-Node Deployment — Plan

Status: in progress (phases 0–5 implemented, chart tested on k3s) · Last updated: 2026-10-03 ·
Spec: [`01_spec.md`](01_spec.md)

How it was built and what was decided along the way. tRPC, Valkey and Node are gone
since [specs/018](../../../specs/018-rust-backend/spec.md); the decisions about state hold.

---

## 1. Approach

App pods are stateless: everything that has to survive lives in
**PostgreSQL** (business data, sessions, running timers), uploaded files go to
a volume or an S3-compatible store, and **Valkey** carries only data that may
be lost — login counters and change events between pods. The JSON API is
**tRPC**, including a server-sent-events subscription that keeps every device
of a user in sync (start the timer on the desktop, stop it on the phone).
Schema changes are versioned migrations applied before new code starts;
scheduled work is claimed atomically in PostgreSQL so it runs once however
many pods exist. Everything is configured through environment variables,
validated at startup. The app ships as a Helm chart for k3s that bundles a
single PostgreSQL and Valkey pod for one-machine setups.

## 2. Target architecture

```
                       Browser (desktop, phone)
                          │  HTTPS: pages · tRPC /api/trpc · SSE live.events
                          ▼
          Ingress (k3s Traefik) — round-robin, no sticky sessions
                 │                       │
                 ▼                       ▼
            app pod A               app pod B        Deployment, replicas ≥ 2, stateless
                 │                       │           initContainer "migrate" per pod
                 └───────────┬───────────┘
                             │  every pod talks to all three
            ┌────────────────┼────────────────┐
            ▼                ▼                ▼
       PostgreSQL          Valkey        Volume or S3
       source of truth     counters,     documents,
                           pub/sub acta:ev screenshots, logos
```

| Component  | Holds                                                         | When it is gone                                                                                                 |
| ---------- | ------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------- |
| PostgreSQL | all business data, sessions, running timers, scheduler claims | pods report not ready (503); no data loss beyond PostgreSQL's own guarantees                                    |
| Valkey     | login-attempt counters, change events                         | throttling falls back to per pod; live updates only within a pod, clients resync on reconnect; **no data loss** |
| Storage    | uploaded files (`fs` volume or `s3` bucket)                   | upload/download fail; rest of the app works                                                                     |
| App pod    | in-flight requests and open event streams                     | the other pod serves; event streams reconnect automatically                                                     |

## 3. Affected parts

| Location                                                                    | Change                                                                                                 |
| --------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------ |
| `src/lib/server/config.ts` _(new)_                                          | All runtime settings from the environment, defaults, `assertConfig()` at startup (E17)                 |
| `src/lib/server/db/schema.ts`, `drizzle/`                                   | `pg-core` schema (§4.2), constraints and `active_timers` (§4.3); versioned migrations                  |
| `src/lib/server/db/index.ts`                                                | `pg.Pool` + `drizzle-orm/node-postgres`, `isUniqueViolation()`                                         |
| `src/lib/server/trpc/` _(new)_                                              | `init.ts` (context, procedures, errors), `router.ts`, `routers/*` — the whole JSON API (E14)           |
| `src/routes/api/trpc/[...trpc]/+server.ts` _(new)_                          | tRPC fetch handler, origin check for mutations                                                         |
| `src/lib/trpc/` _(new)_                                                     | Browser client (batch link + SSE subscription link), `browserQuery`/`refreshAll` for `{#await}` blocks |
| `src/routes/*.remote.ts`, JSON endpoints under `src/routes/api/`            | Removed; logic moved into the routers. Remaining HTTP endpoints carry files only (§4.5)                |
| `src/lib/server/files.ts` _(new)_                                           | Access checks shared by file endpoints and routers                                                     |
| `src/lib/server/uploads.ts`                                                 | `Storage` interface, `fs` and `s3` drivers (E6)                                                        |
| `src/lib/server/redis.ts`, `events.ts` _(new)_                              | Valkey command client with fallback; pub/sub of change events (E2, E8)                                 |
| `src/lib/server/auth.ts`                                                    | Login throttling in Valkey with in-process fallback (E7)                                               |
| `src/lib/server/holidays.ts`                                                | Tick-and-claim scheduler, atomic region replace (E3)                                                   |
| `src/lib/server/trpc/routers/timer.ts`, `src/lib/stopwatch.svelte.ts`       | Server-side timer, live sync, stop books immediately (E1, E16)                                         |
| `src/lib/server/lifecycle.ts`, `src/routes/healthz`, `src/routes/readyz`    | Probes, SIGTERM handling, closing of streams, pool and Valkey (E11)                                    |
| `src/lib/server/db/seed.ts`, `src/routes/+layout.server.ts`                 | Seed at startup under an advisory lock; no seed check per request (E13)                                |
| `src/lib/server/ids.ts`, `entries.ts` _(new)_                               | UUID-based IDs, idempotent entry insert (E9)                                                           |
| `scripts/migrate.js`, `scripts/reset-test-db.js`, `scripts/sqlite-to-pg.js` | Migration runner (advisory lock), e2e reset, optional one-off SQLite import                            |
| `Dockerfile`, `docker-entrypoint.sh`                                        | No native toolchain; migrations only with `MIGRATE_ON_START=1`                                         |
| `docker-compose.yml`, `deploy/compose/`                                     | Profiles: deps (PostgreSQL, Valkey), `s3` (RustFS), `cluster` (2 apps + Caddy round-robin, S3)         |
| `deploy/helm/acta-tempus/` _(new)_                                          | Helm chart (§4.7)                                                                                      |
| `e2e/`                                                                      | Fixed stale selectors; `api.spec.ts` (every router), `timer-sync.spec.ts` (desktop + phone)            |
| `.gitea/workflows/`                                                         | CI job: migrations drift check and apply; image built with `APP_VERSION`                               |

## 4. Interfaces and data

### 4.1 Configuration

Read in `src/lib/server/config.ts`; the Helm values map onto the same names.

| Variable                                                | Default                 | Meaning                                                                       |
| ------------------------------------------------------- | ----------------------- | ----------------------------------------------------------------------------- |
| `DATABASE_URL`                                          | — (required)            | `postgres://…`                                                                |
| `DATABASE_POOL_MAX`                                     | `10`                    | Connections per pod                                                           |
| `REDIS_URL`                                             | — (optional)            | Valkey/Redis; without it throttling and events stay within the pod            |
| `TZ`                                                    | `Europe/Berlin`         | Day boundaries and cron slots; applied to the process at startup              |
| `STORAGE_DRIVER`                                        | `fs`                    | `fs` or `s3`                                                                  |
| `STORAGE_PATH`                                          | `$DATA_DIR/uploads`     | Root of the `fs` driver (`DATA_DIR` defaults to `/data` if present, else cwd) |
| `S3_ENDPOINT`                                           | AWS for `S3_REGION`     | e.g. `http://rustfs:9000`                                                     |
| `S3_REGION`                                             | `us-east-1`             |                                                                               |
| `S3_BUCKET`, `S3_ACCESS_KEY_ID`, `S3_SECRET_ACCESS_KEY` | — (required for s3)     |                                                                               |
| `S3_FORCE_PATH_STYLE`                                   | `true` with an endpoint | Self-hosted stores want path-style URLs                                       |
| `S3_PREFIX`                                             | —                       | Key prefix, so installations can share a bucket                               |
| `ORIGIN`                                                | —                       | Public URL (SvelteKit form origin check)                                      |
| `COOKIE_SECURE`                                         | `true` in production    | `false` for plain-HTTP setups                                                 |
| `ALLOW_DEMO_SEED`                                       | off in production       | `1`: demo org on an empty DB                                                  |
| `MIGRATE_ON_START`                                      | `0`                     | `1`: entrypoint applies migrations (single node)                              |
| `SHUTDOWN_TIMEOUT`                                      | `30`                    | Seconds to drain after SIGTERM (adapter-node)                                 |
| `APP_VERSION`                                           | build time              | Build arg → `kit.version.name`                                                |

Invalid combinations (no postgres URL, `s3` without bucket or keys, unknown
time zone) stop the startup with one message listing all problems.

### 4.2 Schema mapping SQLite → PostgreSQL

| Before (SQLite)                                  | PostgreSQL                                        | Columns                                                              |
| ------------------------------------------------ | ------------------------------------------------- | -------------------------------------------------------------------- |
| `integer` holding epoch **ms**                   | `bigint({ mode: 'number' })` (`epochMs()`)        | every `*_at`, `clocked_in/out`, `valid_from`                         |
| `integer({ mode: 'timestamp' })` (epoch seconds) | `timestamp({ withTimezone: true, mode: 'date' })` | `time_entries.date`, `attendance_records.date`, `work_absences.date` |
| `integer({ mode: 'boolean' })`                   | `boolean`                                         | all flags                                                            |
| `real`                                           | `doublePrecision`                                 | `weekly_hours_target`, `budget_hours`                                |

PostgreSQL `integer` is 32-bit; epoch milliseconds (≈ 1.8 × 10¹²) need
`bigint`. Column names and TypeScript types stay the same.

### 4.3 Constraints and new tables

- `attendance_one_open_per_day` — unique `(user_id, date) WHERE clocked_out IS NULL`.
- `imported_holidays_region_date_name` — unique `(region_id, date, name)`.
- `org_holiday_regions` — primary key `(org_id, region_id)`.
- `holiday_sync_config.claimed_slot_at` — scheduler claim.
- `active_timers` — one row per user: project, activity, description,
  `state` (`running`/`paused`), `started_at` (first start),
  `segment_started_at` (current run, null while paused), `accumulated_ms`,
  `version` (optimistic lock). Deleting the project deletes the timer.

### 4.4 Valkey keys and channels

All keys carry the prefix `acta:`.

| Key / channel                   | Type    | TTL    | Purpose                                                       |
| ------------------------------- | ------- | ------ | ------------------------------------------------------------- |
| `acta:rl:login:<sha256(email)>` | counter | 15 min | Failed login attempts (E7)                                    |
| channel `acta:ev`               | pub/sub | —      | `{ userId, type: 'timer' \| 'attendance' }` for all pods (E8) |

### 4.5 API

**tRPC** at `/api/trpc` (superjson, valibot input schemas):

| Router        | Procedures                                                                                                                             |
| ------------- | -------------------------------------------------------------------------------------------------------------------------------------- |
| `entries`     | `create`, `update`, `delete`                                                                                                           |
| `attendance`  | `history`, `calendarMonth`, `clockIn`, `clockOut`, `resolveUnresolved`, `correctRecord`, `deleteRecord`, `addAbsence`, `deleteAbsence` |
| `worktime`    | `upsertContract`, `deleteContract`, `contractsForUser`, `updateSettings`, `addHoliday`, `deleteHoliday`                                |
| `onboarding`  | `addActivity`, `saveCustomer`, `saveProject`, `saveWorktime`, `complete`, `skip`                                                       |
| `documents`   | `list`, `updateContent`, `delete`                                                                                                      |
| `screenshots` | `list`, `delete`, `deleteRange`                                                                                                        |
| `org`         | `deleteLogo`                                                                                                                           |
| `holidays`    | `preview`, `updateConfig`, `sync`, `refreshRegions` (superadmin), `setSubscription` (org admin)                                        |
| `timer`       | `get`, `start`, `pause`, `resume`, `update`, `stop`                                                                                    |
| `live`        | `events` — subscription over SSE: timer snapshots and attendance hints                                                                 |

**HTTP endpoints** remain only where the body is a file: `POST /api/documents`,
`GET /api/documents/[id]`, `POST /api/screenshots`, `GET /api/screenshots/[id]`,
`GET|POST /api/org/logo`, `GET /api/export/{timesheet,kostenkontrolle}`.
Page forms (login, register, settings) stay SvelteKit form actions.
Probes: `GET /healthz`, `GET /readyz`.

### 4.6 Development

```sh
make deps            # PostgreSQL :5433, Valkey :6379
npm run dev          # migrations, then vite dev; the server seeds an empty DB
npm run test:e2e     # own database acta_tempus_e2e, reset per run
make cluster         # 2 app containers + Caddy round-robin on :3100, uploads in RustFS (S3)
E2E_BASE_URL=http://localhost:3100 npm run test:e2e
```

### 4.7 Kubernetes (Helm chart `deploy/helm/acta-tempus`)

| Object                 | Key settings                                                                                                                                                                                                                                                       |
| ---------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Deployment (app)       | 2 replicas; RollingUpdate `maxUnavailable: 0`, `maxSurge: 1`; topology spread over nodes; initContainer `migrate`; startup/readiness/liveness probes; `preStop: sleep 5`; grace period = `SHUTDOWN_TIMEOUT` + 15 s; non-root, read-only root FS, `emptyDir` `/tmp` |
| ConfigMap / Secret     | Variables from §4.1; `DATABASE_URL`, `REDIS_URL`, S3 keys and the PostgreSQL password in the Secret (password generated once, kept across upgrades); or `existingSecret`s                                                                                          |
| Service, Ingress       | ClusterIP; Ingress class `traefik` (k3s default, streams SSE without settings), host optional, TLS optional                                                                                                                                                        |
| PodDisruptionBudget    | `minAvailable: 1`                                                                                                                                                                                                                                                  |
| HPA                    | optional, `minReplicas: 2`                                                                                                                                                                                                                                         |
| PVC `uploads`          | `fs` driver only; `ReadWriteOnce` on one node, `ReadWriteMany` across nodes; kept on uninstall                                                                                                                                                                     |
| StatefulSet PostgreSQL | optional (default on): one pod, `postgres:17-alpine`, volume, `pg_isready` probes — no HA                                                                                                                                                                          |
| Deployment Valkey      | optional (default on): one pod, no persistence                                                                                                                                                                                                                     |

## 5. Decisions

### E1 — PostgreSQL is the source of truth, also for running timers

**Chosen:** A running timer is a row in `active_timers`. Valkey only tells the
other pods that it changed.
**Alternative:** Timer state in Redis (the initial idea), PostgreSQL only for
finished entries.
**Reason:** A running timer is billable time not written down yet; Redis in
Kubernetes usually runs without durable persistence, and even AOF loses the
last second and needs a volume. The write rate is tiny — one write per
start/pause/resume/stop, never per tick; the ticking is client-side arithmetic.
Two stores for one fact would add a dual-write problem. The Stempeluhr already
works this way (an open `attendance_records` row).

### E2 — Valkey is ephemeral and degradable

**Chosen:** Valkey holds only data that may be lost. Readiness does not depend
on it. Without it: throttling per process (the old behaviour), events within
the pod; clients resync on reconnect.
**Alternative:** Redis as a hard dependency with Sentinel or Cluster.
**Reason:** HA Redis is the most fragile piece in a small setup. Degradable, one
pod without persistence suffices and a restart is a non-event (A13).

### E3 — Scheduler: per-pod tick plus atomic claim in PostgreSQL

**Chosen:** Every pod ticks each minute, computes the latest due slot of the
cron expression (`cron-parser`) and claims it with
`UPDATE … SET claimed_slot_at = $slot WHERE … claimed_slot_at < $slot RETURNING id`;
only the pod that gets a row runs the sync. A slot older than the last config
change/run or older than 24 h is not run retroactively. A region sync fetches
first and replaces in one transaction; a failed fetch keeps the old holidays.
**Alternative:** `node-cron` per pod with a Redis lock and a reschedule
broadcast; a Kubernetes CronJob.
**Reason:** The claim is atomic with the state it protects; a Redis lock can
expire mid-run. Schedule changes need no broadcast. A CronJob cannot follow a
schedule edited in the admin UI.

### E4 — Versioned migrations, applied by an init container; expand/contract

**Chosen:** `drizzle-kit generate` writes SQL migrations to `drizzle/`.
`scripts/migrate.js` applies them under a PostgreSQL advisory lock. In
Kubernetes it runs as the init container of every app pod; with compose the
entrypoint runs it (`MIGRATE_ON_START=1`); in development `npm run dev` runs it.
Migrations must work with the previous release's code (expand → deploy →
contract later), because old and new pods overlap during a rollout.
**Alternative:** `drizzle-kit push` at start; a Helm pre-install/pre-upgrade
hook job.
**Reason:** `push` has no history and may drop columns. The hook job would run
before the bundled PostgreSQL exists on a first install. With the advisory
lock, parallel init containers are safe, and a failing migration keeps the new
pod in `Init` while the old pods keep serving (`maxUnavailable: 0`) — the same
safety the job would give. _(Changed from the first plan, which chose the job.)_

### E5 — `pg` (node-postgres) with a small pool per pod

**Chosen:** `pg.Pool` (`DATABASE_POOL_MAX`, default 10) with
`drizzle-orm/node-postgres`.
**Reason:** Most common driver with Drizzle. 2–4 pods × 10 connections stay far
below PostgreSQL's default `max_connections = 100`.

### E6 — Uploads: `fs` or `s3`, chosen by configuration

**Chosen:** A `Storage` interface with an `fs` driver (directory, e.g. a
volume) and an `s3` driver using signed `fetch` (`aws4fetch`, a few KB, no AWS
SDK) that works with any S3-compatible store. Keys mirror the old paths
(`documents/<id>`, `screenshots/<id>.jpg`, `logos/<orgId>.<ext>`). For local
S3, compose runs RustFS (Apache-2.0, credentials via env, bucket created by an
init container).
**Alternative:** S3 only; the AWS SDK; MinIO for development.
**Reason:** On a single node a volume is the simplest option and needs no extra
service; S3 is the way across nodes without a ReadWriteMany storage class. The
SDK is heavy for three calls. MinIO's community edition stopped shipping
images in 2025.

### E7 — Login throttling: fixed window in Valkey

**Chosen:** Lua `INCR` on `acta:rl:login:<sha256(email)>`; expiry set at the first
failure and renewed at the 5th, so the 5th failure blocks for 15 minutes; a
successful login deletes the key.
**Reason:** A counter with TTL needs no cleanup; hashing keeps emails out of
Valkey; global across pods and restarts (A3).

### E8 — Live sync: tRPC subscription over SSE, one Valkey channel

**Chosen:** `live.events` is a tRPC subscription (server-sent events). It
first yields a snapshot, then a fresh snapshot after every `timer` event and a
hint after every `attendance` event for the user. Mutations publish
`{ userId, type }` on the single channel `acta:ev` after commit; every pod keeps
one subscriber connection and re-emits locally. Streams end on SIGTERM; the
client's `EventSource` reconnects to another pod and resyncs from the snapshot.
**Alternative:** WebSockets; polling; one channel per user.
**Reason:** Only server → client is needed, SSE works with `adapter-node`
without a custom server, and tRPC v11 provides it with types and ping. One
channel avoids per-user subscribe bookkeeping; filtering in-process is cheap at
this scale.

### E9 — IDs: random UUIDs, idempotent create

**Chosen:** `newId(prefix)` = `<prefix>-<randomUUID()>`. A client-supplied
entry ID is accepted for idempotent retries; a conflict with another user's
entry is a 409, never a silent no-op.
**Reason:** B1 lost entries created in the same millisecond.

### E10 — Packaging: one Helm chart with optional bundled PostgreSQL and Valkey

**Chosen:** `deploy/helm/acta-tempus` deploys the app and — by default — one
PostgreSQL StatefulSet and one Valkey pod. `postgresql.enabled=false` +
`database.url` (or `existingSecret`) and `redis.url` switch to external
services.
**Alternative:** CloudNativePG operator; Bitnami charts; Kustomize.
**Reason:** The target is one machine without a redundant database (spec §5
Q3); an operator would be overhead. CloudNativePG stays the upgrade path when
HA is wanted. Bitnami's free images moved to an unmaintained legacy repository
in 2025.

### E11 — Probes, graceful shutdown, version skew

**Chosen:** Liveness checks the process only, readiness checks PostgreSQL and
the shutdown flag. SIGTERM sets the flag and aborts all live subscriptions;
adapter-node drains; `sveltekit:shutdown` closes pool, Valkey and the event
subscriber. `preStop: sleep 5`. `kit.version.name = APP_VERSION` with polling,
so old clients do a full page load after a release.
**Reason:** A DB check in liveness turns an outage into a restart storm; open
streams would otherwise hold the pod until the timeout.

### E12 — Time zone is configuration

**Chosen:** `TZ` (default `Europe/Berlin`) is set on the process at startup;
day boundaries (`midnight()`) and cron slots use it. All pods share it through
one ConfigMap.
**Alternative:** Keep the container default (UTC) as the first plan did to
match existing data; per-user time zones.
**Reason:** There is no production data yet (spec §5 Q5), so the sensible
default can be chosen freely: the users are in Germany, UTC would put a clock-in
at 00:30 on the previous day. Per-user/org zones stay a separate feature.

### E13 — Seed at startup under a lock; transactions for multi-step writes

**Chosen:** `seedDemoIfEmpty()` runs in `init()`: transaction,
`pg_advisory_xact_lock`, seed only if no organization exists. Multi-step writes
(solo signup, org creation, seed, holiday region replace, timer stop) run in
`db.transaction`.
**Reason:** No query per page load; exactly one seed with several pods.

### E14 — tRPC for the JSON API

**Chosen:** tRPC v11 with superjson and valibot schemas replaces SvelteKit
remote functions and the JSON endpoints. Routers live in
`src/lib/server/trpc/routers/`; the browser client in `src/lib/trpc/`. HTTP
endpoints remain only for file bodies; page forms remain form actions.
**Alternative:** Consolidate on remote functions (recommended at first, see
log); leave the mix as it was.
**Reason:** Product owner's decision for one explicit, typed API surface. It
pays off for the live sync: tRPC subscriptions give typed SSE with reconnect
and ping. JSON mutations are checked for a foreign `Origin` explicitly, since
SvelteKit's CSRF check covers form content types only. Queries that render in
`{#await}` blocks load in the browser (`browserQuery`) and reload after
`refreshAll()`, the stand-in for remote queries refreshing on `invalidateAll()`.

### E15 — Valkey instead of Redis

**Chosen:** `valkey/valkey:8` in compose and the chart; the code speaks the
Redis protocol (`ioredis`, `REDIS_URL`) and works with either.
**Reason:** BSD-licensed under the Linux Foundation, protocol-compatible;
Redis changed its license in 2024 (RSAL/SSPL, AGPL added in Redis 8).

### E16 — Stopping the timer books the time immediately

**Chosen:** `timer.stop` deletes the timer and inserts the entry in one
transaction; the client opens that entry in the dialog ("Gestoppte Zeit
gebucht") where it can be edited or discarded (discard deletes it). Every
change carries `version`; a stale device gets a conflict, sees a short hint
and is shown the current state. Time is always taken on the server; the client
corrects its display by the server clock offset.
**Alternative:** Stop returns the duration and the dialog creates the entry
(the old flow).
**Reason:** With several devices the old flow loses time whenever the dialog is
closed or the device sleeps; booking first means stopped time is never lost.
Discarding stays one click.

### E17 — One validated configuration module

**Chosen:** `src/lib/server/config.ts` reads every setting with its default;
`assertConfig()` runs first in `init()`.
**Reason:** Settings were read ad hoc (`process.env` in four places, two
different spellings of `COOKIE_SECURE`); misconfiguration showed up only at
first use.

## 6. Risks and rollback

| Risk                                             | Early sign                                                   | Rollback                                                                           |
| ------------------------------------------------ | ------------------------------------------------------------ | ---------------------------------------------------------------------------------- |
| Migration not backward compatible                | Old pods log SQL errors during a rollout                     | Expand/contract rule in review; `helm rollback` restores the image, not the schema |
| Version skew during rollout                      | 404 on `/_app/immutable/*` or failed tRPC calls after deploy | Version polling + full reload; worst case `strategy: Recreate` for one release     |
| Valkey outage                                    | Warning in logs, `/readyz` shows `redis: down`               | None needed (degraded mode)                                                        |
| SSE buffered by a proxy                          | Live updates arrive in bursts                                | Traefik streams by default; other proxies need buffering off                       |
| `fs` storage on several nodes with ReadWriteOnce | Pods stuck in `ContainerCreating` on a second node           | `accessMode: ReadWriteMany` or `storage.driver: s3`                                |
| Bundled PostgreSQL is a single pod               | Pod or node down → app unready                               | Backups (`pg_dump`, NOTES); external DB or CloudNativePG for HA                    |
| Connection exhaustion with autoscaling           | PostgreSQL `too many clients`                                | Lower `DATABASE_POOL_MAX`, add a pooler                                            |

## 7. Coverage

| Spec | Implementation                                            |
| ---- | --------------------------------------------------------- |
| A1   | §2, §4.7; E1, E2, E6                                      |
| A2   | E9; §4.3 constraints and `active_timers`; E16 `version`   |
| A3   | E7                                                        |
| A4   | E3                                                        |
| A5   | E3; §4.3 unique index                                     |
| A6   | E6                                                        |
| A7   | E4                                                        |
| A8   | E13                                                       |
| A9   | E11; §4.7 RollingUpdate, preStop, PDB                     |
| A10  | §4.7 replicas, topology spread, PDB                       |
| A11  | E11; §4.5 probes                                          |
| A12  | §4.6                                                      |
| A13  | E2                                                        |
| A14  | E1, E8, E16                                               |
| A15  | E12                                                       |
| A16  | `scripts/sqlite-to-pg.js` (optional — no production data) |
