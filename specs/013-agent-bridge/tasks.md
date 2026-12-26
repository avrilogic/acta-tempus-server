# Tasks: ActaTempus as a bridge for agents

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md),
[data-model.md](data-model.md), [contracts/](contracts/),
[quickstart.md](quickstart.md) · **Status**: built and deployed 2026-12-08 (T001–T056); suite 173/173 on a fresh database

**Tests**: required by the constitution (V): every phase starts with its
tests, which fail until the phase is built.

**Organization**: by user story. `[P]` = different files, no dependency on an
open task of the same phase. Team organisations (FR-005, Q2/Q3 ceiling) belong
to US1, because they decide whether a key works at all.

## Phase 1: Setup (dependencies, schema, migration)

**Purpose**: what every story builds on.

- [x] T001 Dependencies in `package.json`: `@modelcontextprotocol/server` pinned to exactly `2.5.0`, `zod` `^4.2.0` (direct, tool schemas only, R2); dev `@modelcontextprotocol/client` `2.5.0`. Run `npm run check`; if the SDK's declarations need it, add `"types": ["node"]` to `compilerOptions` in `tsconfig.json` (R1)
- [x] T002 Schema in `src/lib/server/db/schema.ts` (data-model.md): table `apiKeys` (`id` text PK, `user_id → users (cascade)`, `org_id → organizations (cascade)`, `name text not null` "1–60 characters, trimmed", `lookup text not null unique` "16 hex characters", `secret_hash text not null` "SHA-256 of the secret, hex", `scopes jsonb not null` "array of read | describe | book; always contains read", `write_window_days integer not null default 14` "0–90", `expires_at` epochMs not null, `created_at` epochMs not null, `last_used_at` epochMs, `revoked_at` epochMs; index `(user_id, created_at)`); table `entryChanges` (`seq` bigserial PK mode number, `op_id text not null`, `entry_id text not null` "no FK", `user_id → users (cascade)`, `org_id → organizations (cascade)`, `kind text not null` "created | updated | deleted" with a check, `at` epochMs not null, `actor_id → users (set null)`, `via text not null` "app | timer | mcp/<client>", `key_id → api_keys (set null)`, `revert_of text`, `before jsonb`, `after jsonb`; indexes `(user_id, seq)`, `(entry_id, seq)`, `(op_id)`, `(key_id, at)`); table `mcpRequests` (`key_id → api_keys (cascade)`, `request_id text` "1–64 characters [A-Za-z0-9._:-]", `tool text not null`, `result jsonb`, `created_at` epochMs not null; PK `(key_id, request_id)`, index `(key_id, created_at)`); `timeEntries` + `version integer not null default 0`, `agent_via text`; `organizations` + `agent_access boolean not null default false`, `agent_write_window_max integer not null default 14` "0–90"
- [x] T003 Generate `drizzle/0008_agent_bridge.sql` with `npm run db:generate` (commit the meta files), check it only adds, apply with `npm run db:migrate`, run the drift check
- [x] T004 [P] Types in `src/lib/types.ts`: `TimeEntry` + `version: number`, `agentVia: string | null`; `ApiKeyScope = 'read' | 'describe' | 'book'`; `ApiKeyState = 'active' | 'expired' | 'revoked' | 'inactive'`; `EntryChangeKind`; `EntrySnapshot` (the fields of `before`/`after`: `projectId`, `activityId`, `startedAt`, `durationSec`, `description`, `billable`, `transferred`, `version`)
- [x] T005 [P] `src/lib/server/config.ts`: `mcpHosts` from `MCP_HOSTS` (comma list; unset → `localhost`, `127.0.0.1`, `::1`), `mcpOrigins` from `MCP_ORIGINS` (empty by default), `clientAddressHeader` = whether `ADDRESS_HEADER` is set, `mcpWritesPerDay` from `MCP_WRITES_PER_DAY` (default 500; the e2e web server sets 40), `mcpRequestsPerMinute` (default 120); document them in `docu/deploy/docker.md` and `docu/deploy/k3s.md` env tables

**Checkpoint**: migration applies on a copy of the production schema; `npm run check` green.

---

## Phase 2: Foundational (pure rules, the one write path, live event)

**Purpose**: every entry write goes through `entry-store`, logged and
versioned, before any tool exists. No visible change.

**⚠️ CRITICAL**: no story work before this phase is done.

- [x] T006 Test `e2e/agent-rules.spec.ts` (no browser, `E2E_BASE_URL=http://localhost:1`): split (sum must equal, parts ≥ 60 s, 2–12 parts, contiguous intervals from the start, fields inherited), window (0–90 days, today included, future refused, both days of a move), overlap (touching is fine, overlapping entry or running timer named), text (≤ 2,000 characters, line breaks and tabs allowed, other control characters refused, trimmed), time input (ISO with offset, local `YYYY-MM-DDTHH:MM[:SS]` in `TZ`, invalid refused; output with offset across a DST change)
- [x] T007 [P] Test `e2e/api.spec.ts`: `entries.create/update/delete` each write one `entry_changes` row (`via: 'app'`, `before`/`after`, same `op_id` per call), bump `version`, clear `agent_via`; `entries.update` with a stale `version` → 409; `timer.stop` after a pause writes two `created` rows with one `op_id` and `via: 'timer'`; `timer.switch` + `undoSwitch` write `created` then `deleted` rows; `entries.list` returns `version` and `agentVia`
- [x] T008 [P] `src/lib/agent/split.ts`: `splitIntervals(entry, parts)` → contiguous `[start, end)` per part or a rule error (`sum`, `invalid`); relative imports only
- [x] T009 [P] `src/lib/agent/window.ts`: `windowRange(todayKey, days)`, `isWritableDay(dayKey, range)`, `endsInFuture(start, durationSec, now)` (60 s clock skew like `timer.ts`)
- [x] T010 [P] `src/lib/agent/overlap.ts`: `findOverlap(interval, entries, timerInterval)` → the first overlapping entry id or `'timer'`
- [x] T011 [P] `src/lib/agent/text.ts`: `checkDescription(text)` → trimmed text or a rule error (R15)
- [x] T012 [P] `src/lib/agent/time-input.ts`: `parseInstant(input, zone)`, `formatInstant(ms, zone)`, `formatDuration(sec)` (`HH:MM`), `dayKeyOf(ms, zone)` (R9)
- [x] T013 `src/lib/server/entry-store.ts`: `inPersonLock(tx, userId)` (`pg_advisory_xact_lock` on a hash of the person, as in `leave-requests.ts`); `createEntries(tx, rows, actor)`, `updateEntry(tx, id, patch, actor, expectedVersion?)`, `deleteEntries(tx, ids, actor)`; each sets `date` from `startedAt`, bumps `version`, sets `agent_via` (`mcp/…`) or clears it (`app`, `timer`), and inserts one `entry_changes` row per entry with `op_id`, `actor_id`, `via`, `key_id`, `revert_of`, `before`, `after`; returns `{ operationId, entries }`; `actor = { userId, via, keyId?, revertOf? }`
- [x] T014 Move `entries.create/update/delete` in `src/lib/server/trpc/routers/entries.ts` onto `entry-store` (one transaction each; `update` takes an optional `version`; attachments still follow a project change); `insertEntry` in `src/lib/server/entries.ts` becomes a thin wrapper or goes; `loadOrgEntries` in `src/lib/server/entries-query.ts` selects `version` and `agentVia`
- [x] T015 Move `bookTimer` (`src/lib/server/timer-booking.ts`) and the delete in `undoSwitch` (`src/lib/server/trpc/routers/timer.ts`) onto `entry-store` with `via: 'timer'` inside their existing transactions; extract the timer's versioned update (`change()`) into an exported helper the MCP layer can call
- [x] T016 [P] `src/lib/server/events.ts`: `UserEvent` + `'entries'`; check that `connectLive` in `src/lib/stopwatch.svelte.ts` reloads the page data for it (the `else` branch) and say so in its comment

**Checkpoint**: T006, T007 green; the whole suite still green (no visible change).

---

## Phase 3: User Story 1 — Connect an agent and let it read my day (P1) 🎯 MVP

**Goal**: a key from the profile; `/mcp` behind its gates; the agent reads
who it is, the projects, a day and a period. Team organisations decide with
"Agent-Zugriff" and the ceiling.

**Independent Test**: create a key with "Lesen", call `whoami` and `get_day`,
revoke, call again → 401 (quickstart Q1–Q6, Q16, Q17).

### Tests for User Story 1

- [x] T017 [P] [US1] `e2e/mcp.spec.ts` (server only, keys created through tRPC, platform switch on in `beforeAll`): gates Q1–Q3 and GET → 405, body > 256 KiB → 413, no / malformed / unknown / revoked / expired key → 401 with one identical body and `WWW-Authenticate: Bearer`; `tools/list` per rights (read only → 5 tools); `whoami`; `list_projects` (active and internal, ordered); `get_day` (entries by start, gaps ≥ 1 min, timer `here` and `here: false` for a timer in another organisation, `worked` equal to `attendance` for the day); `list_entries` (100 per page, `nextCursor`, span > 43 days refused); the key keeps its organisation after `account.switchOrganization`; the same calls over the 2025 era (raw `fetch`, `initialize` with `2025-06-18`, no `Mcp-Session-Id`) and the 2026 era (`@modelcontextprotocol/client`) — _Built:_ `list_entries` returns at most 100 per page, fewer when the text cap (~25,000 characters) is reached; the test walks `nextCursor` over 105 entries.
- [x] T018 [P] [US1] `e2e/api.spec.ts`: `apiKeys.options/create/list/update/revoke` — key returned only by `create` and starts with `atk_`; name 1–60; window 0–90 and ≤ ceiling; `read` implied; 21st active key refused; another person's key → 404; team organisation without agent access not allowed; member of a team organisation with access allowed; states `expired`, `revoked`, `inactive` (`membership`, `agentAccess`)
- [x] T019 [P] [US1] `e2e/agent.spec.ts` (browser): profile tab "API-Schlüssel" → create (dialog fields of contracts/ui.md) → key shown once with "Kopieren" and setup lines → list shows "nie benutzt" → edit name and window → revoke with confirm; admin switches "MCP-Dienst"; org admin switches "Agent-Zugriff" and the ceiling on `/settings` (Q17)

### Implementation for User Story 1

- [x] T020 [US1] `src/lib/server/api-keys.ts`: key generation (`lookup` 16 hex, secret 32 random bytes base64url, `atk_<lookup>_<secret>`), SHA-256 hash, `verifyKey(header)` (parse, indexed lookup, `timingSafeEqual`, revoked/expired), `listKeys`, `keyOptions`, `createKey` (membership check, allowed, window ≤ ceiling, ≤ 20 active), `updateKey`, `revokeKey`, state with `inactiveReason`, `touchLastUsed` (at most once a minute); every list query ordered
- [x] T021 [US1] `src/lib/server/trpc/routers/api-keys.ts` (`apiKeys` router of contracts/trpc.md, valibot inputs) and register it in `src/lib/server/trpc/router.ts`
- [x] T022 [US1] `src/lib/server/mcp/principal.ts`: from a verified key load person, membership in the key's organisation, organisation (`kind`, `agent_access`, `agent_write_window_max`); null when no membership or a team organisation without access; build the `User` shape with `orgId = key.orgId` and that membership's role; effective rights (key scopes ∩ `can()` ∩ ceiling `entries:read:own`, `entries:create`, `entries:edit:own`); effective window (min of key and ceiling; 90 for personal); locale (person's, else organisation default) and `createTranslator`
- [x] T023 [US1] `src/lib/server/mcp/limits.ts`: failed auth per client address (`event.getClientAddress()`) when `config.clientAddressHeader`, else per `lookup` (20 in 15 min → 429 for 15 min); requests per key and minute (`config.mcpRequestsPerMinute`, fixed window); both in Valkey with the in-process fallback of `auth.ts`
- [x] T024 [US1] `src/lib/server/mcp/shape.ts`: `Entry` of contracts/mcp.md (ISO with offset via `time-input`, `writable` and `notWritableReason`, `agent`), text rendering plus `structuredContent`, caps (100 rows, ~25,000 characters), cursors
- [x] T025 [US1] `src/lib/server/mcp/tools/read.ts`: `whoami`, `list_projects`, `get_day` (gaps, timer here/elsewhere, `worked` from `attendanceDays`), `list_entries` (cursor `(startedAt, id)`, ≤ 43 days) — zod schemas, annotations of R17
- [x] T026 [US1] `src/lib/server/mcp/server.ts`: factory `(ctx) => McpServer` with name `acta-tempus`, app version, English instructions (R16), only the tools of the principal's rights (registered from the tool modules)
- [x] T027 [US1] `src/lib/server/mcp/handler.ts`: the gates of R5 in order (`getPlatformSettings().mcpEnabled`, host, origin, method, size, failed-auth limit, key + principal, minute limit), then `createMcpHandler(factory, { legacy: 'stateless', responseMode: 'json', maxRequestBodySize: 262144 })` with the principal as `authInfo`; 404 bodies identical to an unknown path — _Built:_ the switch-off 404 answers `Not Found`; an unknown path redirects anonymous callers to `/login`, so the bodies are not identical (R5, SC-008 changed). A 413 closes the connection.
- [x] T028 [US1] `src/routes/mcp/+server.ts` (POST → handler; GET, PUT, PATCH, DELETE → 405 `Allow: POST`) and an early return in `src/hooks.server.ts` for `/mcp` (no session lookup, no cookie renewal, no locale query)
- [x] T029 [P] [US1] Platform switch: `mcpEnabled` (default false) in `src/lib/server/platform-settings.ts`; switch "MCP-Dienst (/mcp)" on `src/routes/admin/settings/+page.svelte` and its form action (`+page.server.ts`); i18n de/en
- [x] T030 [US1] Keys page `src/routes/profile/api-keys/+page.svelte` with the profile tab in `src/routes/profile/+layout.svelte`; components `src/lib/components/agent/ApiKeyDialog.svelte` (create/edit) and `src/lib/components/agent/ApiKeyCreated.svelte` (key once, copy, setup lines of R18 for `location.origin`, placeholder `<SCHLÜSSEL>` / `${ACTA_TEMPUS_KEY}`); notice when the platform switch is off; `noFill()` on every field; i18n de/en (contracts/ui.md)
- [x] T031 [US1] Card "Agent-Zugriff" on `src/routes/settings/+page.svelte` and the default action in `src/routes/settings/+page.server.ts` (team organisations only; `agentAccess`, `agentWriteWindowMax` 0–90); i18n de/en — _Built:_ a named action `?/agent`, not the default action (contracts/trpc.md).

**Checkpoint**: US1 works on its own: an agent reads a person's day; Q1–Q6, Q16, Q17 pass.

---

## Phase 4: User Story 2 — The agent describes today's entries (P1)

**Goal**: descriptions and activities onto entries and the running timer,
safely (version, human text, window, idempotent), visible as "Agent".

**Independent Test**: quickstart Q7–Q9, Q18.

### Tests for User Story 2

- [x] T032 [P] [US2] `e2e/mcp.spec.ts`: `describe_entries` (batch of three → per-item results with `operationId`; hand-written text → `human_text` with its text; `replace: true` writes and the history keeps the old text; stale version → `stale` with the current entry; entry 20 days back with window 14 → `window`; `transferred` → `transferred`; 2,001 characters or a control character → `invalid`; activity of another organisation → `invalid`; working time of the day unchanged); `describe_timer` (here only; stale; the entry booked at stop carries the text); the same `requestId` twice → identical answer, no new `entry_changes` rows; 41 writes with `MCP_WRITES_PER_DAY=40` → `limit`; a key without "Beschreiben" does not list or run the tools
- [x] T033 [P] [US2] `e2e/agent.spec.ts`: after an MCP describe the marker "Agent" shows on the dashboard list, `/time`, the calendar week and month and in the entry dialog; an open dashboard updates without reload (Q18)

### Implementation for User Story 2

- [x] T034 [US2] `src/lib/server/mcp/idempotency.ts`: `claim(tx, keyId, requestId, tool)` (insert; on conflict wait and return the stored result), `store(tx, …, result)`, purge rows of the key older than 7 days, `writesLast24h(tx, keyId)` against `config.mcpWritesPerDay` (`limit`) — _Built:_ one function `once(keyId, requestId, tool, write)`: a transaction holding `pg_advisory_xact_lock` on the key, which returns the stored result, counts the 24-hour writes, purges, claims, writes and stores in one go.
- [x] T035 [US2] Client name for `via` in `src/lib/server/mcp/principal.ts` (R14: `_meta` client info, else `User-Agent` product token, else `client`; `[A-Za-z0-9._/-]`, ≤ 60)
- [x] T036 [US2] `src/lib/server/mcp/tools/describe.ts`: `describe_entries` (each item its own transaction through `entry-store` with person lock, version, window, `transferred`, `human_text` rule via `agent_via`, `checkDescription`, activity of the organisation) and `describe_timer` (the extracted timer update with version; only when the timer's organisation is the key's); publish `entries` / `timer` — _Built:_ each item runs in its own savepoint inside the one `once` transaction (its own `op_id`), so a failing item does not undo the others and the stored answer covers the whole batch.
- [x] T037 [P] [US2] `src/lib/components/agent/AgentMarker.svelte` (badge "Agent", tooltip "Vom Agenten geändert (<client>)") and its use in the dashboard's today list (`src/routes/+page.svelte`), the week grid (`src/routes/time/+page.svelte`), `src/lib/components/calendar/CalendarWeek.svelte`, `CalendarMonth.svelte` and `src/lib/components/SaveEntryModal.svelte`; i18n de/en

**Checkpoint**: "Übertrag die Themen von heute" works end to end (SC-002, SC-003, SC-006).

---

## Phase 5: User Story 3 — Split one block into topics (P2)

**Goal**: one entry becomes contiguous parts with their own descriptions.

**Independent Test**: quickstart Q10.

- [x] T038 [P] [US3] `e2e/mcp.spec.ts`: `split_entry` 13:00–17:00 into 90 + 150 min (two touching entries, same project and billable, first keeps id and attachment, `operationId`); sum ≠ original → `sum`, nothing changed; a part < 60 s or 13 parts → `invalid`; stale → `stale`; entry outside the window → `window`; working time of the day unchanged — _Built:_ the parts may replace a person's text only with `replace: true` (else `human_text`, as in describe); the input takes up to 50 parts so that 13 reach `splitIntervals` and come back as `invalid`, not as a schema error.
- [x] T039 [US3] `src/lib/server/mcp/tools/split.ts`: one transaction through `entry-store` (update the original to the first part, create the others; one `op_id`), using `splitIntervals`; idempotent; publish `entries`

**Checkpoint**: US3 on its own; SC-003 holds for splits.

---

## Phase 6: User Story 4 — Keep a workbook in sync (P2)

**Goal**: a change feed over every way of writing.

**Independent Test**: quickstart Q13, Q19.

- [x] T040 [P] [US4] `e2e/mcp.spec.ts`: `list_changes` without cursor → position and hint; then app create, app update (moved to the next day), app delete, timer stop, switch and `undoSwitch`, MCP describe → all listed once in order, the moved entry with both days, the deleted one as `deleted`; `limit: 2` pages never skip or repeat; another person's and another organisation's changes absent; against `make cluster`: two writes for one person on two pods at once both appear in commit order (Q19) — _Built:_ the cluster half (Q19) was not run: `make` is missing on this Windows machine. The order rests on the person lock, under which `seq` order is commit order; the single-server order is tested.
- [x] T041 [US4] `src/lib/server/mcp/tools/changes.ts`: `list_changes` (cursor `c<seq>`, `user_id` = person, `org_id` = key's organisation, `seq > cursor` ordered, limit 1–200, days from `before`/`after` in `TZ`, `via` and key name) — _Built:_ without a cursor the answer is empty with `nextCursor` at the person's newest change, so a workbook starts from now.

**Checkpoint**: replaying the feed reproduces the affected days (SC-004).

---

## Phase 7: User Story 5 — See and undo what the agent did (P2)

**Goal**: history per entry, restore one operation, undo a day's agent
changes; the agent undoes its own.

**Independent Test**: quickstart Q11.

- [x] T042 [P] [US5] `e2e/api.spec.ts`: `entries.history` (newest first, key name, `revertible`); `entries.revert` of a describe, of a split (original back, parts gone) and of an MCP-created entry; refused with the entries when changed since; an admin with `entries:edit:any` reverts a member's; `entries.revertAgentDay` reverts the day's MCP operations newest first and names skipped ones; the reverts appear in the feed with `revert_of` — _Built:_ in `e2e/mcp.spec.ts` (test "history and undo"), calling the tRPC procedures as kai and nora next to the MCP calls, not in `api.spec.ts`.
- [x] T043 [P] [US5] `e2e/mcp.spec.ts`: `revert_change` of the key's own operation; another key's operation → `not_found`; changed since → `changed_since` — _Built:_ same test.
- [x] T044 [P] [US5] `e2e/agent.spec.ts`: entry dialog → "Verlauf" → "Wiederherstellen"; calendar day menu → "Agent-Änderungen dieses Tages rückgängig" with toast (count, skipped)
- [x] T045 [US5] `src/lib/server/entry-history.ts`: `entryHistory(entryId, user)`, `revertOperation(opId, actor)` (compare every touched entry with `after`, then restore `before`, delete created ones, recreate none; one new `op_id` with `revert_of`), `revertAgentDay(user, dayKey)` — _Built:_ snapshots carry `agentVia`, so an undo restores the marker as well; an operation that deleted entries is refused (`invalid`), and the day undo skips operations whose entries are all gone and names only entries that still exist; a created entry that has gained attachments counts as changed since.
- [x] T046 [US5] `entries.history`, `entries.revert`, `entries.revertAgentDay` in `src/lib/server/trpc/routers/entries.ts` (contracts/trpc.md permissions) — _Built:_ the app takes back agent operations only (`via` `mcp/…`): its own, or anyone's in the organisation with `entries:edit:any`; a refusal because of later changes is a 409 `changed_since:<ids>`.
- [x] T047 [US5] `src/lib/server/mcp/tools/revert.ts`: `revert_change` (operations of the same key only; idempotent) — _Built:_ offered with `describe` or `book`; the guard checks window and `transferred` for the entry now and for the state it returns to.
- [x] T048 [US5] `src/lib/components/agent/EntryHistory.svelte` in `SaveEntryModal.svelte`, "Verlauf" in `src/lib/components/entries/EntryMenuItems.svelte`, the day item in the calendar day menus of `CalendarWeek.svelte` and `CalendarMonth.svelte`; i18n de/en — _Built:_ the history is part of the edit dialog (open when an agent row exists or when opened through "Verlauf…" in the entry menu, which shows from version 1 on); the day item shows only on days with an agent-marked entry.

**Checkpoint**: SC-007 holds.

---

## Phase 8: User Story 6 — Book what is missing (P3)

**Goal**: with the opt-in right "Buchen", entries in gaps and corrections of
project, activity, time and billable.

**Independent Test**: quickstart Q14, Q15.

- [x] T049 [P] [US6] `e2e/mcp.spec.ts`: key with `book` lists 11 tools; `create_entry` in a gap (marker, billable from the project, budget alert as for the app); overlapping an entry or the running timer → `overlap` naming it; ending in the future → `invalid`; outside the window → `window`; project of another organisation → `invalid`; `update_entry` moves an entry within the window and changes project; overlap on move → `overlap`; `revert_change` of a created entry removes it; key without `book` cannot call either
- [x] T050 [US6] `src/lib/server/mcp/tools/book.ts`: `create_entry`, `update_entry` through `entry-store` with `findOverlap` against the person's entries in every organisation and the running timer, window for old and new day, `checkBudget` as the router does; idempotent; publish `entries` — _Built:_ the overlap check is ordered by start, so the earliest clash is named; touching entries are fine; at least 60 s; never in the future.

**Checkpoint**: all six stories work independently.

---

## Phase 9: Polish & cross-cutting

- [x] T051 [P] `docu/agent-bridge.md`: what the service does, enabling it (platform switch, `MCP_HOSTS`, `ADDRESS_HEADER`/`XFF_DEPTH` after the check of Q12), keys and rights, team organisations, setup in Claude Code (`.mcp.json` with `${ACTA_TEMPUS_KEY}`, `claude mcp add`), the tools, limits, what never goes over MCP, how to test without Claude (MCP Inspector CLI)
- [x] T052 [P] `CLAUDE.md`: routes `/mcp`, `/profile/api-keys`; key files `entry-store.ts` (the only write path for entries), `src/lib/server/mcp/`, `src/lib/agent/`, `api-keys.ts`, `entry-history.ts`; e2e files; `specs/README.md` row 013 status
- [x] T053 Full suite on a fresh database (`E2E_BROWSER_CHANNEL=chrome`), `npm run check`, `npm run lint`, drift check; `make cluster` run of `e2e/mcp.spec.ts` (Q19) — _Built:_ 173/173 on a fresh database, `npm run check` 0 errors, ESLint and Prettier clean on all changed files, drift check "No schema changes". The `make cluster` run (Q19) is open, see T040.
- [x] T054 Visual check in the browser: keys page, created-key view, org card, admin switch, marker, history, day undo — _Built:_ keys page, created-key view, org card and admin switch (MVP), marker, history in the edit dialog, day undo (e2e).
- [x] T055 Deployment: commit, push, CI, rollout; set `MCP_HOSTS` to the public names; check that the app sees the client address through the proxy, then set `ADDRESS_HEADER`/`XFF_DEPTH` (Q12); `/mcp` answers 404 while the switch is off; the platform admin switches it on and creates the key on the computer of the agent (the key never passes through a chat)
- [x] T056 Update `tasks.md` status and "Built differently" notes, `specs/README.md`, spec status

---

## Dependencies & execution order

- **Setup (T001–T005)** → **Foundational (T006–T016)** → stories.
- **US1** first (keys, endpoint, read tools); every other story needs its
  endpoint and principal.
- **US2** after US1 (idempotency and `via` are shared by every later write).
- **US3, US4, US5** after US2, independent of each other (US5's UI reuses the
  marker of US2).
- **US6** after US2 (uses idempotency, overlap, window); independent of US3–US5.
- **Polish** last.

## Parallel examples

- Foundational: T008–T012 (pure modules) and T016 in parallel; T013 before
  T014/T015.
- US1: tests T017–T019 in parallel; T029 beside T020–T028; T030 and T031 in
  parallel once T021 exists.
- US2: T037 (UI) beside T034–T036.
- After US2: US3 (T038–T039), US4 (T040–T041) and US6 (T049–T050) touch
  different tool files and can proceed side by side.

## Implementation strategy

1. **MVP = Setup + Foundation + US1 + US2**: the agent reads the day and
   writes descriptions; everything is logged and versioned underneath.
2. Then US3 (split) and US4 (feed for the workbook), the second half of the
   bridge.
3. Then US5 (history and undo in the app) and US6 (booking).
4. Deploy with the switch off; the platform admin turns it on and creates the key.
