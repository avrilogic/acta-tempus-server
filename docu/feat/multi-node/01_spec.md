# Multi-Node Deployment — Spec

Status: implemented, published as ActaTempus (review pending) · Last updated: 2026-10-04

What must hold, not how it is built. Technology choices live in
[`02_plan.md`](02_plan.md) — with one exception: §2.1 lists the constraints set
up front by the product owner.

---

## 1. Problem

Today the app can only run as **exactly one process**. Code review on
2026-10-03 (commit `a04b95f` plus working tree) found these blockers for a
second replica:

| #   | Where                                                                           | What happens with 2+ pods                                                                                                                                                                                                      |
| --- | ------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| P1  | `src/lib/server/db/index.ts:8`                                                  | The SQLite file is opened by the process from a volume. A ReadWriteOnce volume mounts on one node only; SQLite over a network filesystem is not safe for concurrent writers. **Hard limit: `replicas: 1`.**                    |
| P2  | `src/lib/server/auth.ts:14`                                                     | Login throttling is an in-process `Map`. With N pods an attacker gets 5 × N attempts per 15 min, and every restart/deploy resets the counters.                                                                                 |
| P3  | `src/hooks.server.ts:10`, `src/lib/server/holidays.ts:16,256`                   | Every pod starts its own holiday-sync cron → N syncs per slot. Changing the schedule in the admin UI reschedules only the pod that served that request; the others keep the old schedule until restart.                        |
| P4  | `src/lib/server/holidays.ts:144`                                                | A sync deletes all holidays of a region, then fetches over HTTP, then inserts row by row, without a transaction. Readers see no holidays during the fetch; two overlapping runs (P3, or manual + scheduled) insert duplicates. |
| P5  | `src/lib/server/uploads.ts`, `api/documents`, `api/screenshots`, `api/org/logo` | Uploads go to the local filesystem. A file uploaded through pod A returns 404 on pod B.                                                                                                                                        |
| P6  | `docker-entrypoint.sh:9`                                                        | Every container start runs `drizzle-kit push --force`: N pods change the schema in parallel, with no migration history, and `--force` may drop columns without asking.                                                         |
| P7  | `src/routes/+layout.server.ts:39`                                               | Every page load runs `SELECT * FROM organizations` only to decide whether to seed. Two pods on an empty DB seed twice.                                                                                                         |
| P8  | `src/lib/stopwatch.svelte.ts:76`                                                | A running timer exists only in the browser's `localStorage`: not visible on another device, lost when site data is cleared, invisible to the server.                                                                           |
| P9  | `src/lib/server/attendance.ts:11`                                               | `midnight()` uses the process time zone; the image sets no `TZ`, so production computes day keys in the container's default (presumably UTC). Pods with a different `TZ` would compute different days.                         |

Two of them are **bugs already today** that become more likely with more pods
and more users:

| #   | Where                                                                                                            | Effect                                                                                                                                                                                                                                                         |
| --- | ---------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| B1  | `src/routes/+layout.svelte:338`, `src/routes/entries.remote.ts:82,96`, `src/routes/api/entries/+server.ts:18,33` | Entry IDs are `'e-' + Date.now()` (generated in the browser) and the insert uses `onConflictDoNothing()` while always returning `success: true`. Two entries created in the same millisecond — by **any** two users — collide; the second is silently dropped. |
| B2  | `src/routes/attendance/attendance.remote.ts:311`                                                                 | Clock-in checks "already clocked in?" and then inserts, with no database constraint. Two parallel clock-ins (double tap, two devices) create two open records.                                                                                                 |

## 2. Goal

The app runs on Kubernetes with at least two interchangeable replicas: any
request can be served by any pod, losing a pod loses neither data nor
availability, and a running timer is server-side state visible on every device
of its user.

### 2.1 Constraints (given)

- PostgreSQL is the primary database; Redis(-compatible) is an additional component.
- Development: dependencies run in Docker, the app via `npm run dev`.
- Production: a Kubernetes app with **at least 2 pods**, target k3s.
- Everything runs on one system for now; no redundant database cluster.
- Uploads either on a path/volume or in S3, chosen by configuration.
- The JSON API is tRPC (product owner's decision, plan E14).
- Goal of the live timer: the app open on desktop and phone at the same time;
  start a timer on one device, stop it on the other.

### Non-goals

- Multi-region / geo distribution, sharding, read replicas for app queries.
- High availability for Redis (Sentinel / Cluster) — see requirement A13.
- Offline-capable timer with conflict merging when the device reconnects.
- Changing day-boundary semantics to user or org time zones (P9 is only pinned
  here, not fixed — separate feature).
- Replacing session cookies with JWTs or another auth model.
- WebSockets, a custom Node server, or leaving SvelteKit / `adapter-node`.
- Observability stack (metrics, tracing, dashboards) beyond health endpoints and logs.
- Per-tenant database isolation (schema or DB per org).

## 3. Requirements

| ID  | Requirement                                                                                                                                                                                                                                     | Why                                                         |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------- |
| A1  | Pods are stateless: any request can be served by any replica, without sticky sessions. A session created on one pod is valid on all.                                                                                                            | Core of horizontal scaling (P1).                            |
| A2  | Concurrent writes never lose or duplicate data: parallel entry creation stores every entry; a user has at most one open attendance record per day and at most one running timer — enforced by the database.                                     | B1, B2; more pods = more concurrency.                       |
| A3  | Login throttling counts failed attempts globally, across pods and restarts: 5 failures for one account within 15 min block further attempts for that account.                                                                                   | P2.                                                         |
| A4  | Scheduled jobs run exactly once per due slot, regardless of replica count. Schedule changes take effect on all pods within 60 s without restart. A slot missed because no pod was running is caught up.                                         | P3.                                                         |
| A5  | A holiday sync replaces a region's holidays atomically: readers see either the old or the new set, never an empty or duplicated one.                                                                                                            | P4.                                                         |
| A6  | Uploaded files are readable from every pod and survive deletion of all app pods.                                                                                                                                                                | P5.                                                         |
| A7  | Schema changes are applied exactly once per release, before new code serves traffic, from versioned and reviewable migrations. App pods never change the schema. A failed migration stops the release while the old version keeps serving.      | P6.                                                         |
| A8  | Demo data is never created on the request path. Seeding is an explicit, idempotent action and refuses in production unless `ALLOW_DEMO_SEED=1`.                                                                                                 | P7.                                                         |
| A9  | A rolling update causes no failed requests.                                                                                                                                                                                                     | Deploys must not be visible to users.                       |
| A10 | Losing one pod (crash, node drain) keeps the app available; voluntary disruptions never take down all pods at once.                                                                                                                             | Purpose of ≥ 2 pods.                                        |
| A11 | Every pod reports liveness (process alive) and readiness (able to serve: database reachable, not shutting down) separately. A database outage makes pods unready, it does not restart them.                                                     | Correct routing without restart storms.                     |
| A12 | Development: one command starts all dependencies locally; `npm run dev` and the e2e suite run against them.                                                                                                                                     | Constraint §2.1.                                            |
| A13 | Failure of Redis loses no persisted data and keeps the app usable in a defined degraded mode (per-pod login throttling, no live updates).                                                                                                       | Redis without HA must not become a single point of failure. |
| A14 | A running timer is server-side state: every device/tab of the user shows a change within 2 s; it survives loss of browser storage, restart of all app pods and restart of Redis; conflicting concurrent actions are resolved deterministically. | P8; original motivation for Redis.                          |
| A15 | Day boundaries are identical on every pod and unchanged for existing data.                                                                                                                                                                      | P9; migration must not shift days.                          |
| A16 | Existing production data (database and uploads) is migrated completely and verifiably.                                                                                                                                                          | No data loss at cutover.                                    |

## 4. Acceptance

"Cluster" = the deployment with 2 replicas behind a round-robin ingress, or the
local `cluster` compose profile (2 app containers behind a round-robin proxy,
see plan §4.6) for checks that do not need Kubernetes.

| ID  | Check                                                                                                                                                                                       | Expected                                                                                                                                                                                                    |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A1  | Run `npm run test:e2e` against the local `cluster` profile (strict round-robin → consecutive requests hit different pods).                                                                  | Suite passes unchanged.                                                                                                                                                                                     |
| A2  | Script: 50 parallel `createEntry` calls for one user; then 10 parallel `clockIn` calls for one user; then 10 parallel `startTimer` calls.                                                   | 50 rows; exactly 1 clock-in succeeds, 9 × HTTP 409, 1 open row in DB; exactly 1 timer row.                                                                                                                  |
| A3  | 6 failed logins for one email, alternating pods; then `kubectl rollout restart deploy/acta-tempus`; then a 7th attempt with the **correct** password.                                       | 6th and 7th attempts are blocked.                                                                                                                                                                           |
| A4  | `replicas: 3`, holiday schedule `* * * * *`, wait 3 min; then change schedule in the admin UI to `*/2 * * * *`.                                                                             | Exactly 3 sync runs logged across all pods; after the change the next run follows the new schedule within 60 s.                                                                                             |
| A5  | Start a manual sync while a scheduled one runs; query the region's holidays every 100 ms during both.                                                                                       | Every query returns the full set; afterwards no duplicate `(region_id, date, name)`.                                                                                                                        |
| A6  | Upload a document via pod A; download it 50 × round-robin; `kubectl delete pod -l app=acta-tempus`; download again.                                                                         | All 200 with identical SHA-256.                                                                                                                                                                             |
| A7  | `helm upgrade` with a release containing a new migration; then one with a deliberately broken migration.                                                                                    | Migration job log shows it applied once, app pods log no schema activity; broken one: release fails, old pods keep serving, `helm history` shows failure.                                                   |
| A8  | Fresh DB, 2 pods with `ALLOW_DEMO_SEED=1` started at the same moment; then restart both; separately a production pod without the flag on an empty DB.                                       | Exactly one demo org after the first start, still one after the restart; without the flag no orgs. Request handling never queries `organizations` for seeding.                                              |
| A9  | k6 at 20 req/s (logged-in user, mixed pages + `createEntry`) for 3 min while running `kubectl rollout restart deploy/acta-tempus`.                                                          | 0 responses ≥ 500, 0 connection errors.                                                                                                                                                                     |
| A10 | Same load; `kubectl delete pod <one of two>`. Separately: `kubectl drain` the node of the second-to-last pod.                                                                               | No failed requests; drain waits instead of evicting the last available pod.                                                                                                                                 |
| A11 | Make PostgreSQL unreachable for 60 s (e.g. scale the DB to 0 / network policy).                                                                                                             | `/readyz` → 503, `/healthz` → 200, pod restart count unchanged; ready again ≤ 10 s after DB returns.                                                                                                        |
| A12 | Fresh clone: `make deps && npm ci && npm run dev`; then `npm run test:e2e`.                                                                                                                 | App with demo data on :5173; e2e green.                                                                                                                                                                     |
| A13 | Stop Redis while two users work (navigate, create entries, run a timer, log in); start it again after 2 min.                                                                                | No 5xx; login works; timer state intact; live updates resume without page reload.                                                                                                                           |
| A14 | Same user in two browsers. Start timer in A; pause in B; restart all app pods and Redis; clear `localStorage` in A and reload; then press "stop" in A and "resume" in B at the same moment. | B shows running ≤ 2 s; A shows paused ≤ 2 s; timer still present with correct elapsed time after restarts and storage loss; one action wins, the other client receives the current state, no corrupt timer. |
| A15 | For 50 sampled attendance records and entries: compare the local date key before (SQLite, production container) and after (PostgreSQL, cluster pods).                                       | All identical; `/attendance` shows the same days.                                                                                                                                                           |
| A16 | Run the migration verification against a copy of the production DB, then open one document, one screenshot and one logo.                                                                    | Per table: equal row counts, equal `SUM(duration_sec)`, equal min/max of every timestamp column; existing user logs in with their password; files open.                                                     |

## 5. Open questions

Answered by the product owner on 2026-10-03 ("make sensible assumptions"):

| #   | Question                              | Answer → decision                                                                                                                |
| --- | ------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| Q1  | Which Kubernetes?                     | k3s; ingress Traefik (k3s default). Chart prepared for anyone who wants to deploy that way.                                      |
| Q2  | Which storage?                        | Configurable: path/volume (`fs`, default) or S3; lightweight S3 for dev (RustFS) → plan E6                                       |
| Q3  | PostgreSQL in or outside the cluster? | Everything on one system, no HA: one bundled PostgreSQL pod, external DB optional → plan E10                                     |
| Q4  | Time zone?                            | Configuration like storage: `TZ`, default `Europe/Berlin` → plan E12                                                             |
| Q5  | Migrate production data?              | No real production data yet; the SQLite import stays as an optional tool (A16 optional)                                          |
| Q6  | Redis or Valkey?                      | The more open one: Valkey (BSD) → plan E15                                                                                       |
| Q7  | Timer behaviour?                      | From the user's view: stopping books the time immediately, then edit or discard → plan E16. Team view of running timers: not now |
| Q8  | Split the timer into its own feature? | Stays here; goal is start on one device, stop on the other (§2.1, A14)                                                           |
