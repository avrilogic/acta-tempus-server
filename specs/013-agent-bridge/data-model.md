# Data Model: ActaTempus as a bridge for agents

Migration `drizzle/0008_agent_bridge.sql`, additive only (the previous
release keeps working beside it). Epoch-ms columns are `bigint` (`epochMs()`),
IDs from `newId()`.

## New table `api_keys`

| Column              | Type                               | Rules                                                           |
| ------------------- | ---------------------------------- | --------------------------------------------------------------- |
| `id`                | text PK                            | `newId('key')`                                                  |
| `user_id`           | text → `users.id`, cascade         | the key's person                                                |
| `org_id`            | text → `organizations.id`, cascade | fixed at creation; must be one of the person's memberships      |
| `name`              | text not null                      | 1–60 characters, trimmed ("Claude Arbeitsrechner")              |
| `lookup`            | text not null, unique              | 16 hex characters, random; the visible prefix `atk_<lookup>`    |
| `secret_hash`       | text not null                      | SHA-256 of the secret, hex (R3)                                 |
| `scopes`            | jsonb not null                     | array of `read` \| `describe` \| `book`; always contains `read` |
| `write_window_days` | integer not null default 14        | 0–90 (FR-031); effective value capped by the organisation       |
| `expires_at`        | bigint not null                    | creation + 30/90/180/365 days; default 90                       |
| `created_at`        | bigint not null                    |                                                                 |
| `last_used_at`      | bigint                             | written at most once a minute                                   |
| `revoked_at`        | bigint                             | set once; never cleared                                         |

Indexes: unique `lookup`; `(user_id, created_at)`.

States: **active** (not revoked, not expired, membership exists, team
organisation has agent access) → **revoked** (by the person) or **expired**
(time) — both final. A key whose person left the organisation, or whose team
organisation switched agent access off, is **inactive** while that lasts
(answers 401) and becomes active again if the condition is undone before
expiry.

Editable later: `name`, `scopes`, `write_window_days`. Not editable:
`org_id`, `expires_at`, `lookup`, `secret_hash`.

## New table `entry_changes`

One row per entry touched by a write. The feed, the provenance, the history
and undo read it.

| Column      | Type                                 | Rules                                                                                                     |
| ----------- | ------------------------------------ | --------------------------------------------------------------------------------------------------------- |
| `seq`       | bigserial PK (`bigint`, mode number) | ever increasing; per person in commit order (R6)                                                          |
| `op_id`     | text not null                        | `newId('op')`; shared by all rows of one write (a split, a timer booking with several segments, a revert) |
| `entry_id`  | text not null                        | no FK: rows outlive deleted entries                                                                       |
| `user_id`   | text → `users.id`, cascade           | the entry's person (feed key)                                                                             |
| `org_id`    | text → `organizations.id`, cascade   | the entry's organisation (via its project)                                                                |
| `kind`      | text not null                        | `created` \| `updated` \| `deleted`                                                                       |
| `at`        | bigint not null                      | server time of the write                                                                                  |
| `actor_id`  | text → `users.id`, set null          | who acted (the person, an admin, the key's person)                                                        |
| `via`       | text not null                        | `app` \| `timer` \| `mcp/<client>` (R14)                                                                  |
| `key_id`    | text → `api_keys.id`, set null       | the key for `mcp/…`                                                                                       |
| `revert_of` | text                                 | `op_id` this write reverted, else null                                                                    |
| `before`    | jsonb                                | entry fields before (null for `created`)                                                                  |
| `after`     | jsonb                                | entry fields after (null for `deleted`)                                                                   |

Entry fields in `before`/`after`: `projectId`, `activityId`, `startedAt`,
`durationSec`, `description`, `billable`, `transferred`, `version`, and
`agentVia` (added while building US5, 2026-12-08: an undo restores who wrote
the text; older rows lack it and count as null).

Indexes: `(user_id, seq)` for the feed; `(entry_id, seq)` for the history;
`(op_id)` for undo; `(key_id, at)`.

The days a change concerns are derived, not stored: the local day of
`before.startedAt` and of `after.startedAt` (both when they differ).

## New table `mcp_requests`

| Column       | Type                          | Rules                                            |
| ------------ | ----------------------------- | ------------------------------------------------ |
| `key_id`     | text → `api_keys.id`, cascade |                                                  |
| `request_id` | text                          | 1–64 characters `[A-Za-z0-9._:-]`                |
| `tool`       | text not null                 | the tool called                                  |
| `result`     | jsonb                         | the answer of the first call; null while it runs |
| `created_at` | bigint not null               |                                                  |

Primary key `(key_id, request_id)`; index `(key_id, created_at)` for the
daily cap and the purge (older than 7 days, R7).

## Changed table `time_entries`

| Column      | Type                       | Rules                                                                                             |
| ----------- | -------------------------- | ------------------------------------------------------------------------------------------------- |
| `version`   | integer not null default 0 | +1 on every write through `entry-store`                                                           |
| `agent_via` | text                       | `mcp/<client>` of the last change over MCP; null after any change from the app or the timer (R10) |

## Changed table `organizations`

| Column                   | Type                           | Rules                                   |
| ------------------------ | ------------------------------ | --------------------------------------- |
| `agent_access`           | boolean not null default false | team organisations only (Q2)            |
| `agent_write_window_max` | integer not null default 14    | 0–90, ceiling of the keys' windows (Q3) |

## Platform setting

`platform_settings` row `mcpEnabled` (boolean, default false) through
`PlatformSettings` in `platform-settings.ts`.

## Derived values

- **Effective rights** of a call: key scopes ∩ abilities of the role in the
  key's organisation ∩ MCP ceiling (R4).
- **Effective write window**: min(`write_window_days`,
  organisation ceiling; 90 for personal organisations). An entry is writable
  when its local day ∈ [today − window, today] and `transferred` is false.
- **Cursor**: `c<seq>`, opaque to the agent; `null` asks for a starting
  position.

## Rules the store enforces (every way)

- The transaction takes the person's advisory lock before reading or writing
  their entries (R6).
- `date` follows `startedAt` (specs/009); `version` increments; one
  `entry_changes` row per entry; `agent_via` set or cleared by the way.
- Deleting writes a `deleted` row with `before` (tombstone); only the app and
  reverts delete, never a tool.
