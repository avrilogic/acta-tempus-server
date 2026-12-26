# Implementation Plan: Agents manage master data; no write window in a personal organisation

**Branch**: `015-agent-master-data` (on `main`) | **Date**: 2026-12-11 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/015-agent-master-data/spec.md`
(clarified 2026-12-11: Q1 B — also team organisations, Q2 B — history of
every change; reviewed by Fable)

## Summary

Three parts on top of the agent bridge of specs/013:

1. **Unlimited write window in personal organisations.** A key gets a flag
   `write_window_unlimited`; its `write_window_days` stays at 90 so a pod of
   the previous release reads at most 90 (FR-005). The principal's window
   becomes `number | null`; `whoami` says `unlimited: true`.
2. **Master data over MCP.** A fourth key right `masterdata` ("Stammdaten")
   needs `projects:manage`, `customers:manage` and `activities:manage` in the
   key's organisation (solo owners and org admins). Read tools for every key
   (`list_projects` extended, `get_project`, `list_customers`,
   `list_activities`); write tools with the right (`create_/update_customer`,
   `create_/update_project`, `create_/update_activity`). No delete tool.
3. **One write path with history, marker and undo.** `master-data.ts` becomes
   the only writer of `customers`, `projects` and `activities` for the app,
   the onboarding, the default activities and agents: it validates with the
   shared pure rules, checks that customer and lead belong to the
   organisation, writes, logs one `master_data_changes` row per row with
   before/after, sets the marker column `agent_via` and tells every member's
   open pages to reload. `revert_change` and the app's history take an
   agent's operation back while the rows are still as it left them; undoing
   a creation removes the row only while nothing refers to it, checked under
   the row's lock.

## Technical Context

**Language/Version**: TypeScript 6, Node 22 (as deployed)

**Primary Dependencies**: SvelteKit 2, Svelte 5 runes, tRPC v11, Drizzle ORM
on `pg`, `@modelcontextprotocol/server` 2.5.0 and `zod` 4 (tool schemas, as in
013), valibot (forms). No new dependency.

**Storage**: PostgreSQL. One additive migration `0011_agent_master_data.sql`:
table `master_data_changes`; columns `api_keys.write_window_unlimited`,
`customers.agent_via`, `projects.agent_via`, `activities.agent_via`
([data-model.md](data-model.md)). Valkey only for the live hints (as today).

**Testing**: Playwright. `e2e/master-data-rules.spec.ts` without a browser
(limits, colour, short name, snapshot equality, window range);
`e2e/mcp.spec.ts` a 015 block (rights, every new tool, duplicate, budget,
idempotency, undo incl. references and changed_since, unlimited window,
team rules); `e2e/api.spec.ts` the new procedures; `e2e/master-data.spec.ts`
in the browser (marker, history, undo, live reload of a second page,
validation of the app forms).

**Target Platform**: Linux containers, ≥ 2 stateless replicas (Docker,
k3s chart).

**Project Type**: Web application (SvelteKit) with the MCP endpoint of 013.

**Performance Goals**: list tools answer in under 300 ms at p95 for 500
projects (one query plus the all-time spent aggregate already used by the
layout).

**Constraints**: Answers within `TEXT_CAP` (25,000 characters): descriptions
cut to 300 characters in lists, pages of 100 rows. Expand-only migration.

**Scale/Scope**: Tens to hundreds of master-data rows per organisation;
change rows grow with edits (a few per day). 4 read + 6 write tools, 1
router, 1 history component in 3 dialogs, the key dialog.

## Constitution Check

_GATE: Must pass before Phase 0 research. Re-check after Phase 1 design._

| Principle                               | How this plan meets it                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| --------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **I. Replicas are stateless**           | Change rows, markers and keys live in PostgreSQL; idempotency and the daily budget are `once()` of 013 (PostgreSQL). The agents' duplicate check is serialised by a transaction advisory lock per organisation, so it holds across pods. Live hints go through the existing Valkey channel (lost hint = stale page until the next load).                                                                                                                                         |
| **II. Access is decided on the server** | The `masterdata` right needs all three manage abilities of the key's membership, rechecked on every call; keys may carry it only where the person has them (and "Agent-Zugriff" for teams). Every ID (customer, project, lead, activity) is scoped to the key's organisation; the same scoping now also guards the app's forms (today missing for customer and lead). The history procedures check the organisation; undo in the app needs the manage ability of the row's kind. |
| **III. Bookings are never lost**        | No delete over MCP. Undoing a creation locks the row (`FOR UPDATE`, which conflicts with the key-share lock every referencing insert takes) and counts entries, running timers, documents, screenshots and projects before deleting; a reference means refusal. A project's customer change never touches entries. App deletes keep the rules of `deletion.ts` and are logged.                                                                                                   |
| **IV. Time is unambiguous**             | The write window keeps its day boundaries in the server zone; "unbegrenzt" only removes the lower bound; future and "Übertragen" stay refused.                                                                                                                                                                                                                                                                                                                                   |
| **V. Every user flow has a test**       | New and extended spec files above, including a two-page live reload; `check`, `lint`, migration drift green before commit.                                                                                                                                                                                                                                                                                                                                                       |
| **VI. German interface, English code**  | UI text through `i18n.t()` (de/en); tool names, descriptions and instructions English; refusals in the person's language. IDs via `newId()`; every list ordered.                                                                                                                                                                                                                                                                                                                 |

No violation. Re-checked after Phase 1: unchanged.

## Project Structure

### Documentation (this feature)

```text
specs/015-agent-master-data/
├── plan.md              # This file
├── research.md          # Phase 0: decisions R1–R12
├── data-model.md        # Phase 1: table, columns, snapshots
├── quickstart.md        # Phase 1: validation scenarios
├── contracts/
│   ├── mcp.md           # new and changed tools, whoami, revert_change
│   ├── trpc.md          # apiKeys changes, masterData router
│   └── ui.md            # key dialog, marker, history in the dialogs
├── checklists/requirements.md
└── tasks.md             # Phase 2 (/speckit-tasks)
```

### Source Code (repository root)

```text
drizzle/0011_agent_master_data.sql        # master_data_changes; agent_via ×3; write_window_unlimited

src/lib/masterdata/rules.ts               # pure: limits, colour, short name, snapshots, diff (relative imports)
src/lib/agent/window.ts                   # windowRange(today, days | null)
src/lib/agent/errors.ts                   # reasons 'duplicate', 'referenced'
src/lib/schemas/{customer,project,activity}.ts   # limits from rules.ts

src/lib/server/master-data.ts             # the one write path: create/update/delete, log, marker, publish
src/lib/server/master-data-history.ts     # history of a row, revert of an operation (refs check)
src/lib/server/events.ts                  # 'masterdata' + publishOrgEvent
src/lib/server/api-keys.ts                # unlimited window, masterdata right per org
src/lib/server/mcp/principal.ts           # NEEDS.masterdata, windowDays: number | null
src/lib/server/mcp/server.ts              # register master-data tools, instructions
src/lib/server/mcp/shape.ts               # writeWindow with null
src/lib/server/mcp/tools/read.ts          # whoami window shape; list_projects extended
src/lib/server/mcp/tools/masterdata.ts    # get_project, list_customers, list_activities, create_/update_*
src/lib/server/mcp/tools/revert.ts        # also master-data operations
src/lib/server/trpc/routers/api-keys.ts   # writeWindowDays: number | null
src/lib/server/trpc/routers/master-data.ts# history, revert
src/lib/server/deletion.ts                # deleteProject through master-data.ts
src/lib/server/default-activities.ts      # through master-data.ts
src/lib/server/trpc/routers/onboarding.ts # through master-data.ts
src/routes/projects/+page.server.ts       # actions through master-data.ts
src/routes/customers/+page.server.ts      # actions through master-data.ts
src/routes/settings/activities/+page.server.ts

src/lib/components/agent/ApiKeyDialog.svelte     # "unbegrenzt", "Stammdaten"
src/lib/components/agent/MasterDataHistory.svelte # history + undo in the three dialogs
src/routes/projects/+page.svelte, src/routes/projects/[id]/+page.svelte,
src/routes/customers/+page.svelte, src/routes/settings/activities/+page.svelte  # marker, history

e2e/master-data-rules.spec.ts, e2e/mcp.spec.ts, e2e/api.spec.ts, e2e/master-data.spec.ts
```

**Structure Decision**: One SvelteKit package as before; master data gets the
same shape as entries in 013 (pure rules, one server write path, a history
module, MCP tools in their own file).

## Complexity Tracking

No constitution violation to justify.
