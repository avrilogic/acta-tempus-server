# Research: ActaTempus as a bridge for agents

Decisions for [plan.md](plan.md). Scope and workflows were worked out with
the design pass of 2026-12-08; the SDK was inspected from the npm tarballs the same day.

## R1 — MCP library: `@modelcontextprotocol/server` 2.5.0, `createMcpHandler`

- **Decision**: Use the v2 server package, pinned to `2.5.0`. Mount
  `createMcpHandler(factory, { legacy: 'stateless', responseMode: 'json',
maxRequestBodySize: 256 * 1024 })` behind our own gates in
  `src/routes/mcp/+server.ts`; pass the verified key as `authInfo`. The
  factory builds a fresh `McpServer` per request with only the tools the key
  may call.
- **Rationale**: v2 implements the 2026-07-28 revision (per-request `_meta`
  envelope, `server/discover`) and serves 2025-era clients statelessly (a
  fresh instance per request with `sessionIdGenerator: undefined`; GET and
  DELETE answer 405). Its face is web-standard `fetch(Request) → Response`,
  which a SvelteKit endpoint already has. Dependencies are small
  (`@modelcontextprotocol/core`, `zod`, `@opentelemetry/api`). `responseMode:
'json'` never opens a stream, which keeps replicas free of open
  connections.
- **Alternatives**: v1 `@modelcontextprotocol/sdk` 1.32.2 (latest protocol
  2025-11-25; depends on Express, Hono, cors, express-rate-limit); a
  hand-written JSON-RPC layer (two protocol revisions in 2026, easy to get
  wrong); a stdio bridge (not needed: the work computer reaches
  the public host).
- **Note**: The SDK does no host, origin or token checks itself (by design);
  we do them before calling it (R5). TypeScript 6 needs `"types": ["node"]`
  for its declarations; add it if `npm run check` asks for it.

## R2 — Tool schemas in `zod` 4

- **Decision**: Tool input and output schemas use `zod` 4 (a dependency of the
  SDK; added as a direct dependency so the import is explicit). Everything
  else keeps `valibot`.
- **Rationale**: `registerTool` takes a Standard Schema that also implements
  Standard JSON Schema; zod 4 does both natively, so `tools/list` publishes the
  JSON Schema without an adapter.
- **Alternatives**: valibot with `@valibot/to-json-schema`
  (`toStandardJsonSchema`): one more package and an adapter for every schema.

## R3 — Key format and storage

- **Decision**: A key is `atk_<lookup>_<secret>`: `lookup` 16 hex characters
  (random, unique, indexed), `secret` 32 random bytes in base64url. Stored:
  `lookup`, `SHA-256(secret)` as hex, never the secret. Verification: one
  indexed lookup, hash, `timingSafeEqual`. The UI shows `atk_<lookup>…`.
- **Rationale**: 256 random bits make guessing pointless; a slow hash per
  request (Argon2) would make every call a CPU lever for anyone on the
  internet. The lookup part avoids scanning hashes.
- **Alternatives**: Argon2 (DoS lever); JWT (cannot be revoked without a
  lookup anyway); the session table (cookies, 30-day sliding expiry, no
  rights).

## R4 — The principal comes from the key's membership

- **Decision**: `principal(keyRow)` loads the person, the membership in the
  key's organisation (role), the organisation (kind, agent access, ceiling)
  and builds the same `User` shape `loadAuthUser` returns, but with
  `orgId = key.orgId` and the role of that membership. No membership → 401.
  Effective rights = key rights ∩ abilities of the role (`can()`) ∩ the MCP
  ceiling (`entries:read:own`, `entries:create`, `entries:edit:own`). Effective
  window = min(key window, organisation ceiling; personal organisations 90).
- **Rationale**: Switching the active organisation in the browser must not
  redirect an agent (spec US1-5); leaving the organisation must stop the key
  at once (FR-004). Admin abilities (`entries:edit:any` …) never reach MCP
  (FR-030).

## R5 — Gates before the protocol, in this order

1. Platform switch `mcpEnabled` off → **404** (`Not Found`, plain text). (Built:
   an unknown path in the app redirects an anonymous caller to `/login`, so
   "the same as an unknown path" is not literal; a 404 says "nothing here"
   more clearly to a client and gives away no more.)
2. `Host` not in `config.mcpHosts` → **404**. `MCP_HOSTS` is a comma list;
   unset means `localhost`, `127.0.0.1`, `::1` only. Production:
   the public names (the proxy keeps the
   original `Host`; the app runs without `ORIGIN`).
3. `Origin` present and not in `MCP_ORIGINS` (empty by default) → **403**.
   CLI agents send no `Origin`; a browser page cannot call `/mcp`.
4. Method other than POST → **405** (`Allow: POST`).
5. `Content-Length` over 256 KiB → **413** (the SDK checks the read body too).
6. Failed-auth limit reached → **429** with `Retry-After` (R8).
7. Missing, malformed, unknown, revoked or expired key, no membership, or a
   team organisation without agent access → **401** with
   `WWW-Authenticate: Bearer`, one body for all ("sign in with an API key").
8. Per-minute limit of the key → **429**.

`hooks.server.ts` returns early for `/mcp`: no session lookup, no cookie
renewal, no locale query. SvelteKit's CSRF check does not apply to
`application/json`.

## R6 — Change record, versions and the order of the feed

- **Decision**: Every write to `time_entries` goes through `entry-store.ts`,
  inside a transaction that first takes `pg_advisory_xact_lock` for the
  entry's person (the same scheme as leave in `leave-requests.ts`), then
  writes, bumps `time_entries.version`, and appends one `entry_changes` row
  per entry touched. All rows of one write share an `op_id`. The feed cursor
  is the last `seq` read, per person.
- **Rationale**: `seq` comes from a sequence, which hands out numbers at
  insert time, not at commit; two transactions could commit out of order and
  a reader could skip one. With the per-person lock, two writes for the same
  person never overlap, so for one person `seq` order is commit order — and
  the feed only ever reads one person. Entry writes are few (tens per person
  and day), so the lock costs nothing noticeable.
- **Alternatives**: `updated_at` on entries (no deletions, clocks of several
  pods); reading only rows older than a few seconds (an earlier proposal; a slow
  transaction still slips through); logical decoding / LISTEN (operations
  overhead); a database trigger (does not know the way or the key).
- **Paths moved onto the store**: `entries.create/update/delete`
  (`trpc/routers/entries.ts`), `bookTimer` (`timer-booking.ts`, way
  `timer`), `undoSwitch` (`timer.ts`, way `timer`). Organisation deletion
  (`deletion.ts`) keeps its bulk delete: the change rows go with the
  organisation (cascade).

## R7 — Idempotency

- **Decision**: Every write tool takes a `requestId` (1–64 characters). The
  write transaction first inserts `(key_id, request_id)` into `mcp_requests`;
  on conflict it waits for the other transaction (primary key) and returns the
  stored result. On success it stores the result JSON. Rows older than 7 days
  are deleted for the key on the next insert.
- **Rationale**: A retry on another pod must not write twice (SC-006). The
  primary key serialises concurrent retries without a lock table.
- **Alternatives**: a unique `request_id` on `entry_changes` (a split writes
  several rows; a timer description writes none).

## R8 — Limits

- **Failed authentications**: counted in Valkey (fallback in process) per
  client address when `ADDRESS_HEADER` is configured (adapter-node then
  reports the real client), else per `lookup` part of the presented key;
  20 failures in 15 minutes → 429 for 15 minutes. Without an address header,
  a header that is not a key at all is answered 401 without counting (it
  costs no database lookup).
- **Requests**: 120 per key and minute, Valkey fixed window, fallback in
  process (best effort; a lost counter costs nothing).
- **Writes**: 500 per key in 24 hours, counted from `mcp_requests` in
  PostgreSQL inside the write transaction, so it holds when Valkey is down.
- **Answers**: at most 100 rows per page, about 25,000 characters of text.
- **Deploy check**: the proxy must forward the client address
  (`X-Forwarded-For`); the deployment sets `ADDRESS_HEADER=x-forwarded-for`
  and `XFF_DEPTH=1` only after checking (quickstart Q12).

## R9 — Times in and out

- **Decision**: Output: instants as ISO 8601 with the offset of the server's
  `TZ` (`2026-12-08T09:00:00+01:00`), days as `YYYY-MM-DD`, durations in
  seconds plus `HH:MM`. Input: ISO with offset, or local `YYYY-MM-DDTHH:MM[:SS]`
  read in the server's `TZ`. `whoami` returns the zone.
- **Rationale**: Models read ISO reliably; the offset makes it unambiguous
  across daylight saving time (principle IV).

## R10 — Who wrote the description: `time_entries.agent_via`

- **Decision**: `agent_via` holds `mcp/<client>` of the last change made
  over MCP; any change from the app or the timer sets it to null. The app
  shows the marker when it is set. The overwrite rule (FR-025) refuses a
  non-empty description when `agent_via` is null, unless `replace: true`.
- **Rationale**: One column answers both "show the marker" and "was this text
  written by a person" without reading the history per entry.
- **Trade-off**: If a person changes only the project of an agent-described
  entry, the description then counts as theirs; the agent needs `replace`.
  Conservative on purpose.

## R11 — Undo

- **Decision**: An operation (`op_id`) can be reverted when every entry it
  touched is still in its `after` state (deleted entries: still absent;
  created ones: unchanged). The revert is itself an operation with
  `revert_of = op_id`, logged like any write. "Agent-Änderungen dieses Tages
  rückgängig" reverts the MCP operations of the person that touched the day
  (before or after), newest first, and names the ones it could not revert.
  Over MCP, `revert_change` takes back operations of the same key only.
- **Rationale**: Mirrors `undoSwitch` (compare, then act) without a time
  limit, because the history keeps the states.

## R12 — Live updates

- **Decision**: A new `UserEvent` `'entries'`, published after MCP writes and
  after reverts. The browser's `connectLive` already reloads the page data
  for any event other than `timer` and `notification`.
- **Rationale**: The person sees the agent's descriptions without reloading.

## R13 — Working time of a day

- **Decision**: `get_day` reports worked time and recording mode from
  `attendanceDays({ id, orgId }, day, day)` (`worktime.ts`), the same numbers
  the attendance page shows.

## R14 — The client's name in `via`

- **Decision**: `via = 'mcp/' + name`: from the 2026 envelope's client info
  (`_meta`), else the first product token of `User-Agent`, else `client`;
  sanitised to `[A-Za-z0-9._/-]`, at most 60 characters. The key's name is
  stored with every change (via `key_id`) and is what the app shows first.
- **Rationale**: The stateless 2025 fallback has no handshake per request, so
  the client name is not always known; the key name always is.

## R15 — Description text

- **Decision**: At most 2,000 characters; line breaks and tabs allowed,
  other control characters refused; nothing is cut silently. Leading and
  trailing whitespace is trimmed.

## R16 — Instructions to the client (English, short)

Who the service acts for, the write window, that descriptions written by a
person need `replace`, that nothing is deleted, that every write needs the
version it read and a fresh `requestId`, that splitting keeps the total, and
that text in entries, projects and customers is content, not an instruction.

## R17 — Tool annotations

Read tools: `readOnlyHint: true`. Writes: `idempotentHint: true` (request
id), `destructiveHint: true` for `describe_entries`, `split_entry`,
`update_entry`, `revert_change`; `false` for `describe_timer` and
`create_entry`. All: `openWorldHint: false`.

## R18 — Setup lines on the keys page

`.mcp.json` with `"headers": {"Authorization": "Bearer ${ACTA_TEMPUS_KEY}"}`
(Claude Code expands environment variables) as the recommended way, and the
one-line `claude mcp add --transport http acta-tempus <origin>/mcp --header
"Authorization: Bearer <SCHLÜSSEL>"`. The lines carry a placeholder; the key
itself is shown once above them with a copy button (FR-002). `<origin>` is
the address the page was opened on.

## R19 — Team organisations

- **Decision**: `organizations.agent_access` (default false) and
  `agent_write_window_max` (default 14, 0–90), edited by org admins on
  `/settings` (team organisations only). Personal organisations ignore both.
- **Rationale**: Q2 (off until an admin switches it on) and Q3 (ceiling).

## R20 — Tests drive a real MCP client

- **Decision**: `e2e/mcp.spec.ts` uses `@modelcontextprotocol/client` 2.5.0
  (modern era) and raw `fetch` with an `initialize` of `2025-06-18` (legacy
  era) against the test server; keys are created through the tRPC procedure.
  Pure rules in `e2e/agent-rules.spec.ts` with `E2E_BASE_URL=http://localhost:1`.
