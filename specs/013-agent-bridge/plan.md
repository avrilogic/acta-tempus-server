# Implementation Plan: ActaTempus as a bridge for agents

**Branch**: `013-agent-bridge` (on `main`) | **Date**: 2026-12-08 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/013-agent-bridge/spec.md`
(clarified 2026-12-08: Q1 A, Q2 A, Q3 A as a key setting)

## Summary

ActaTempus gets an MCP service at `/mcp` that an agent (Claude Code on a person's
work computer) reaches over the public host with a personal API key. The
service is stateless: every request builds a fresh MCP server for the key's
person and organisation (`@modelcontextprotocol/server` v2,
`createMcpHandler`, the 2026-07-28 revision plus the stateless 2025 fallback).
The agent reads the day, the projects and the entries, describes entries and
the running timer, splits a timer block into topics, books what is missing
with the opt-in right "Buchen", follows a change feed for its workbook and
undoes its own changes.

Underneath, every write to a time entry goes through one server module
(`entry-store.ts`): it takes a per-person transaction lock, bumps the entry's
new `version`, and appends a row to the new table `entry_changes` with
before/after, the way (app, timer, `mcp/<client>`) and the key. That one
table is the change feed's cursor, the tombstone for deletions, the
provenance shown in the app ("Agent" marker, history) and the source of undo.
Keys live in `api_keys` (hashed, one organisation, rights, write window,
expiry); team organisations switch agent access on and set the ceiling of the
write window. The platform switch keeps `/mcp` a 404 until the superadmin
turns it on.

## Technical Context

**Language/Version**: TypeScript 6, Node 22 (as deployed)

**Primary Dependencies**: SvelteKit 2, Svelte 5 runes, tRPC v11 (superjson),
Drizzle ORM on `pg`, shadcn-svelte / bits-ui, svelte-sonner. **New:**
`@modelcontextprotocol/server` 2.5.0 (pinned exactly; brings
`@modelcontextprotocol/core` and `zod` 4), `zod` 4 as a direct dependency
for the tool schemas only ([research.md](research.md) R1, R2). Dev:
`@modelcontextprotocol/client` 2.x for the e2e tests.

**Storage**: PostgreSQL. One additive migration `0008_agent_bridge.sql`:
tables `api_keys`, `entry_changes`, `mcp_requests`; columns
`time_entries.version`, `time_entries.agent_via`,
`organizations.agent_access`, `organizations.agent_write_window_max`; a
platform setting `mcpEnabled` as a row in `platform_settings`
([data-model.md](data-model.md)). Valkey for the per-minute and failed-auth
counters only (in-process fallback).

**Testing**: Playwright: `e2e/agent-rules.spec.ts` without a browser for the
pure rules (split, window, overlap, description, time input),
`e2e/mcp.spec.ts` against the server with an MCP client (both protocol eras,
gates, every tool, idempotency, feed), `e2e/api.spec.ts` for the new
procedures, `e2e/agent.spec.ts` in the browser (keys page, org switch,
marker, history, undo). The change feed's ordering and the idempotent retry
also against `make cluster`.

**Target Platform**: Linux containers, ≥ 2 stateless replicas behind
round-robin (containers, k3s chart); MCP clients over HTTPS on the
public host and the LAN host.

**Project Type**: Web application (SvelteKit, server and client in one
package) with an added machine endpoint.

**Performance Goals**: A tool call answers in under 300 ms at p95 for a day
or a page of 100 entries; key verification is one indexed lookup and one
SHA-256 (no Argon2 per request).

**Constraints**: Stateless (no MCP sessions, no SSE subscriptions), request
bodies ≤ 256 KiB, at most 100 rows per page and about 25,000 characters of
text per answer, 120 requests per key and minute (best effort), 500 writes
per key and 24 h (exact, from PostgreSQL). Expand-only migration.

**Scale/Scope**: A handful of keys per person; change rows grow with entry
writes (tens per person and day). 9 + 2 tools, 1 page, 2 settings cards,
1 marker with history in the entry dialog and the calendar.

## Constitution Check

_GATE: Must pass before Phase 0 research. Re-check after Phase 1 design._

| Principle                               | How this plan meets it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| --------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **I. Replicas are stateless**           | `createMcpHandler` builds a server per request; no MCP session ids, no SSE listen streams (`responseMode: 'json'`). Keys, idempotency rows, change rows and settings are in PostgreSQL; the platform switch is read through `getPlatformSettings()` (10 s cache, same on every pod). Per-minute and failed-auth counters in Valkey with the in-process fallback of `auth.ts`; the daily write cap is counted in PostgreSQL so it holds when Valkey is down. Allowed hosts come from `config` (`MCP_HOSTS`).                                |
| **II. Access is decided on the server** | The principal is built from the key's membership (`memberships` of the key's organisation), never from `users.org_id`. Every tool checks `can(principal, ability)` and the key's rights; every ID (entry, project, activity) is scoped to the key's organisation and the key's person. Admin abilities are cut by the MCP ceiling. `/mcp` ignores the session cookie. The org card is a `/settings` form action, covered by `WRITE_GUARDS` (`settings:manage`). Keys are managed through `authedProcedure` and only for one's own account. |
| **III. Bookings are never lost**        | No deletion over MCP. Split, describe, create, update and revert are one transaction each, version-checked, under the person's lock. `entry_changes` keeps before/after of every change, deletions included (an improvement for the app's own deletes). Reverts refuse when the entry changed since. Migration `0008` only adds; the previous release writes entries without logging them during a rollout, which the feed documents (positions start at deploy).                                                                          |
| **IV. Time is unambiguous**             | Stored as before (epoch ms, `durationSec`, `date` = start). Tools speak ISO 8601 with the offset of the server's `TZ` and accept local times in that zone; `whoami` names the zone. The running timer stays server state; describing it goes through the same versioned update as the app.                                                                                                                                                                                                                                                 |
| **V. Every user flow has a test**       | New spec files above; `api.spec.ts` covers the new procedures; the feed ordering and idempotency run against `make cluster`. `check`, `lint`, migration drift green before commit.                                                                                                                                                                                                                                                                                                                                                         |
| **VI. German interface, English code**  | UI text through `i18n.t()` (de/en). Tool names, descriptions and instructions are English (read by models, not people); refusals the server writes for the agent use `createTranslator()` in the person's language. New IDs via `newId()`; every list query ordered.                                                                                                                                                                                                                                                                       |

No violation. The new dependency is tracked below. Re-checked after Phase 1
(data model and contracts): unchanged; the change record strengthens III
(deletions now leave a tombstone with the entry as it was).

## Project Structure

### Documentation (this feature)

```text
specs/013-agent-bridge/
├── plan.md              # This file
├── research.md          # Phase 0: decisions R1–R20
├── data-model.md        # Phase 1: tables, columns, states
├── quickstart.md        # Phase 1: validation scenarios
├── contracts/
│   ├── mcp.md           # Endpoint, gates, tools with inputs and outputs
│   ├── trpc.md          # New and changed procedures
│   └── ui.md            # Keys page, org card, admin switch, marker, history
├── checklists/requirements.md
└── tasks.md             # Phase 2 (/speckit-tasks)
```

### Source Code (repository root)

```text
drizzle/0008_agent_bridge.sql            # tables api_keys, entry_changes, mcp_requests; columns

src/lib/agent/                           # pure rules, relative imports only
├── split.ts                             # parts → contiguous intervals, sum check
├── window.ts                            # write window, future check
├── overlap.ts                           # interval overlap against entries and timer
├── text.ts                              # description limit, control characters
└── time-input.ts                        # ISO / local time parsing and formatting in TZ

src/lib/server/
├── entry-store.ts                       # THE write path for time_entries: lock, version, log, agent_via
├── entry-history.ts                     # history of an entry, revert of an operation, revert of a day
├── api-keys.ts                          # create, list, update, revoke, verify (hash, lookup), principal
├── mcp/
│   ├── handler.ts                       # gates (switch, host, origin, method, size, auth, limits) → createMcpHandler
│   ├── principal.ts                     # key → person, organisation, rights, window, locale
│   ├── server.ts                        # McpServer factory: tools filtered by rights, instructions
│   ├── limits.ts                        # per-minute (Valkey + fallback), failed auth, daily cap (PG)
│   ├── idempotency.ts                   # mcp_requests: claim, store result, purge
│   ├── shape.ts                         # text + structuredContent, caps, cursors
│   └── tools/{read,describe,split,changes,book,revert}.ts
├── trpc/routers/api-keys.ts             # apiKeys.list/create/update/revoke
├── trpc/routers/entries.ts              # create/update/delete through entry-store; history, revert, revertDay
├── timer-booking.ts, trpc/routers/timer.ts  # bookTimer and undoSwitch through entry-store
├── platform-settings.ts                 # + mcpEnabled
├── config.ts                            # + MCP_HOSTS, client address header
└── events.ts                            # + 'entries'

src/routes/
├── mcp/+server.ts                       # POST → handler; GET/DELETE → 405
├── profile/api-keys/+page.svelte        # keys page (tRPC)
├── settings/+page.svelte, +page.server.ts   # card "Agent-Zugriff" (team organisations)
└── admin/settings/…                     # switch "MCP-Dienst"

src/lib/components/agent/
├── ApiKeyDialog.svelte                  # create / edit
├── ApiKeyCreated.svelte                 # key shown once + setup lines
├── AgentMarker.svelte                   # "Agent" badge on an entry
└── EntryHistory.svelte                  # history list with restore

src/hooks.server.ts                      # /mcp: no session cookie, no locale lookup

e2e/agent-rules.spec.ts, e2e/mcp.spec.ts, e2e/agent.spec.ts, e2e/api.spec.ts (+)
docu/agent-bridge.md                     # setup and operation guide
```

**Structure Decision**: One SvelteKit package as before. The MCP layer is a
thin adapter in `src/lib/server/mcp/` over domain modules that the tRPC
routers use as well (`entry-store`, `entry-history`, `api-keys`); the pure
rules live in `src/lib/agent/` so they are tested without a browser, like
`src/lib/worktime/` and `src/lib/leave/`.

## Phases (for tasks.md)

1. **Foundation**: migration, `entry-store` with lock/version/log and every
   existing write path moved onto it (entries router, `bookTimer`,
   `undoSwitch`), pure rules, platform switch, config.
2. **US1 (P1)**: keys (table, page, router), endpoint with gates, principal,
   read tools (`whoami`, `list_projects`, `get_day`, `list_entries`).
3. **US2 (P1)**: `describe_entries`, `describe_timer`, `agent_via`,
   idempotency, live event; marker in the app.
4. **US3 (P2)**: `split_entry`.
5. **US4 (P2)**: `list_changes`.
6. **US5 (P2)**: history, revert of an operation (app and `revert_change`),
   revert of a day.
7. **US6 (P3)**: right "Buchen": `create_entry`, `update_entry`.
8. **Team organisations**: card "Agent-Zugriff" with ceiling (FR-005).
9. **Polish**: docs (`docu/agent-bridge.md`, CLAUDE.md), cluster run,
   deployment (hosts, client address header), a first key.

## Complexity Tracking

| Violation                                                       | Why Needed                                                                                                                                                | Simpler Alternative Rejected Because                                                                                                                                                |
| --------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| New runtime dependency `@modelcontextprotocol/server` (+ `zod`) | Speaks both MCP eras (2026-07-28 per-request envelope and the 2025 handshake) stateless, with the web-standard `Request`/`Response` SvelteKit already has | A hand-written JSON-RPC layer would have to follow a protocol that changed twice in 2026; v1 (`@modelcontextprotocol/sdk` 1.32) only knows 2025-11-25 and pulls in Express and Hono |
| A write module every entry write must pass (`entry-store.ts`)   | The change feed is only true if no write bypasses it (SC-004)                                                                                             | Logging in each router separately was how `updatedAt`-style fields drift; a database trigger would not know the way or the key                                                      |
