# Feature Specification: A new engine under the same interface

**Feature Branch**: `rust-backend`

**Created**: 2026-12-25

**Status**: Implemented 2026-12-25, live since 2026-12-26

**Input**: Rebuild ActaTempus to be really fast. Start with the backend, move
all of it, check that it works, then change more and more of the frontend, so
that the interface stays and everything behind it is replaced.

## Context: where the time goes today

Measured 2026-12-25 on a desktop PC, production build, one process, PostgreSQL 17
in Docker, 25 requests each after a warm-up:

| Request                                 | 621 entries (a small instance in daily use) | 50 000 entries, 5 565 of them in the window |
| --------------------------------------- | ------------------------------------------- | ------------------------------------------- |
| `/healthz`                              | 5.7 ms                                      | 5.2 ms                                      |
| data of `/time` (`__data.json`)         | 32 ms, 201 KB                               | 152 ms, 1 792 KB                            |
| page `/`                                | 40 ms, 202 KB                               | 175 ms, 1 612 KB                            |
| data of `/reports`                      | 46 ms, 391 KB                               | not measured                                |
| `timer.get`                             | 8 ms, 0.1 KB                                | not measured                                |
| 16 clients at once on the data of `/time` | 49 requests/s                             | not measured                                |

The container of before held 93 MB of memory with two people.

Two causes, and only one of them is the language. Every navigation and every
`invalidateAll()` after a save loads the organisation's last **90 days of
entries** with customers, projects, people and activities again. A faster
server alone would send the same 201 KB sooner. So the feature has two halves:
a backend in Rust, and pages that ask for what they show.

## User Scenarios & Testing

### User Story 1 - The new backend can do everything the old one can (P1)

Every rule, right, message and side effect of today's backend exists in the new
one, on the same database, before a page uses it.

**Independent Test**: the API tests in `e2e/` run against the new backend with
the same expectations as against the old one.

**Acceptance Scenarios**:

1. **Given** the same database content, **When** the same call is made to the
   old and the new backend, **Then** both answer the same and leave the same rows.
2. **Given** a session cookie or an API key made by the old backend, **When** it
   is used at the new one, **Then** it is accepted, and the other way round.
3. **Given** both backends run on one database, **When** they write at the same
   time, **Then** no entry is lost or booked twice: the locks are the same.

### User Story 2 - Pages move one after the other (P2)

A page that has moved gets its data from the new backend; the others go on as
before. Nobody notices except by speed.

**Independent Test**: the browser tests of a page pass unchanged after its move.

### User Story 3 - A click loads what the page shows (P2)

**Independent Test**: the size and the number of requests of a navigation,
measured before and after with the data above.

### User Story 4 - One small program (P3)

When the last page has moved, the service is one program without Node, with the
pages in it.

## Requirements

- **FR-001**: The database stays: same tables, same rows. A database of 0.3 is
  taken over by itself, whatever of the migrations it has.
  A migration works with the previous release's code (constitution III).
- **FR-002**: The interface stays as it is: look, texts, addresses, shortcuts.
- **FR-003**: `/mcp`, `/api/export/*`, `/api/documents`, `/api/screenshots`,
  `/api/org/logo`, `/api/reports`, `/healthz` and `/readyz` keep their addresses
  and formats. Agents with a key notice nothing.
- **FR-004**: Sessions, passwords and API keys go on working.
- **FR-005**: Every message a person sees stays word for word.
- **FR-006**: Several replicas can run (constitution I).
- **FR-007**: A step can be taken back by deploying the previous release.
- **FR-008**: Texts, numbers and days follow the zone in `TZ`, also across the
  change between summer and winter time.

## Success Criteria

- **SC-001**: Data of a page of a small instance in daily use: at most 5 ms at
  the server (p50, same machine and method as above).
- **SC-002**: A navigation between two pages already seen transfers at most
  20 KB; saving an entry reloads at most the days it touches.
- **SC-003**: The process holds at most 30 MB of memory at rest.
- **SC-004**: The suite in `e2e/` is green, without a test being weakened.

## Result

Measured 2026-12-25 on the same PC and database container as above, release
build, 30 requests each after a warm-up. "Data" is what one click asks for, all
its calls at once; the way to the database and back alone takes 1 ms there.

| Page | Before: 621 entries | Now: 621 entries | Before: 50 000 | Now: 50 000 |
| ---- | ------------------- | ---------------- | -------------- | ----------- |
| `/healthz` | 5.7 ms | 0.5 ms | 5.2 ms | 0.4 ms |
| `/` (dashboard) | 40 ms, 202 KB | 7.2 ms, 2.0 KB | 175 ms, 1 612 KB | 7.1 ms, 2.7 KB |
| `/time` | 32 ms, 201 KB | 3.3 ms, 1.5 KB | 152 ms, 1 792 KB | 6.6 ms, 4.1 KB |
| `/calendar` | not measured | 3.2 ms, 1.7 KB | not measured | 6.1 ms, 3.5 KB |
| `/reports` | 46 ms, 391 KB | 3.8 ms, 1.0 KB | not measured | 4.5 ms, 0.5 KB |
| `/projects` | not measured | 3.4 ms, 0.7 KB | not measured | 21.8 ms, 0.6 KB |
| `/attendance` | not measured | 4.1 ms, 0.9 KB | not measured | 8.3 ms, 0.9 KB |
| 16 clients at once on the data of `/time` | 49 requests/s | 1 850 calls/s | not measured | 1 200 calls/s |
| Memory at rest | 93 MB (in daily use) | 23 MB | not measured | 25 MB |

Sizes are what goes over the wire (compressed now, as the browser gets it;
before, the numbers are uncompressed).

- **SC-001**: met on every page but the dashboard, whose six calls together take
  7 ms; each of them alone takes at most 5 ms.
- **SC-002**: met: 1 to 4 KB. The first visit loads 548 KB of program, once per
  version, at most; a page loads its own part of it.
- **SC-003**: met on Windows. In the container it is still to be read off.
- **SC-004**: met: 134 browser and API tests and 44 rule tests in `webui/`, the
  other rules as tests of `acta-rules`. What a test expected of HTTP pages (403
  for a page one may not see) it now expects of the text and of the call.
- Old and new wrote to one database at the same time (25 rounds of starting and
  stopping one timer, 40 entries at once, 25 changes to one entry): nothing
  lost, nothing booked twice.

## Clarifications

2026-12-25, while the backend was being built:

- **The whole way, on the base of the starter template**: Connect-RPC with a
  contract in `proto/`, not a protocol of our own.
- **No server-side rendering.** SvelteKit 3 is built as a static app and served
  by the Rust program; Node is only needed to build it.
- **Connect in its binary form** between browser and server.

With that, nothing runs in a mixed state any more: user story 2 (pages move one
after the other behind a pass-on to Node) is dropped, the pages move together.

Decided by the implementer:

- **Rust, not Go.** A forgotten field
  is a compile error instead of a zero.
- **Connect with a contract in `proto/`, not tRPC.** Every newer project does so.
- **No Valkey any more.** It carries login counters and change events only;
  PostgreSQL does both (`LISTEN`/`NOTIFY` and a small table). One container less.
