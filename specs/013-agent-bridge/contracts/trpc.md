# Contract: tRPC procedures (new and changed)

All with `authedProcedure` unless noted; errors via `error(status, msg)`.

## `apiKeys` (new router)

| Procedure | Input                                                                                                       | Output                                                                                                                                                                                                                                       | Rules                                                                                                                 |
| --------- | ----------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| `list`    | –                                                                                                           | `[{ id, name, prefix, orgId, orgName, scopes, writeWindowDays, effectiveWindowDays, expiresAt, createdAt, lastUsedAt, revokedAt, state: 'active' \| 'expired' \| 'revoked' \| 'inactive', inactiveReason?: 'membership' \| 'agentAccess' }]` | own keys only, newest first                                                                                           |
| `options` | –                                                                                                           | `{ organisations: [{ id, name, kind, allowed, ceiling }] }`                                                                                                                                                                                  | the person's memberships; `allowed` false for team organisations without agent access                                 |
| `create`  | `{ name, orgId, scopes: ('describe' \| 'book')[], writeWindowDays, expiresInDays: 30 \| 90 \| 180 \| 365 }` | `{ id, key, prefix }` — `key` only here, once                                                                                                                                                                                                | org must be a membership and allowed; window 0–90 and ≤ ceiling; `read` is implied; at most 20 active keys per person |
| `update`  | `{ id, name?, scopes?, writeWindowDays? }`                                                                  | `{ ok: true }`                                                                                                                                                                                                                               | own, not revoked; same checks                                                                                         |
| `revoke`  | `{ id }`                                                                                                    | `{ ok: true }`                                                                                                                                                                                                                               | own; sets `revoked_at`                                                                                                |

## `entries` (changed)

- `create`, `update`, `delete`: unchanged inputs and outputs; now through
  `entry-store` (lock, `version`, `entry_changes` with `via: 'app'`,
  `agent_via` cleared). `update` accepts an optional `version`; when given and
  stale → 409 (the app may start sending it later).
- `list`: each entry now carries `version` and `agentVia`.

| New procedure    | Input                   | Output                                                                                                        | Rules                                                                                                                      |
| ---------------- | ----------------------- | ------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| `history`        | `{ id }`                | `[{ seq, operationId, kind, at, via, keyName, actorName, revertOf, before, after, revertible }]` newest first | entry visible to the user (own, or `entries:read:all` in the org)                                                          |
| `revert`         | `{ operationId }`       | `{ ok: true, entries: id[], removed: id[] }`; 409 `changed_since:<id>,<id>` names the entries changed since   | agent operations (`via` `mcp/…`) on own entries, or any member's with `entries:edit:any`; logged `via: 'app'`, `revert_of` |
| `revertAgentDay` | `{ day: 'YYYY-MM-DD' }` | `{ reverted: number, skipped: [{ entryId, reason }] }`                                                        | own MCP operations touching the day, newest first                                                                          |

_Built (2026-12-08):_ the app takes back agent operations only (its own and
the timer's changes have their own undo). `revertAgentDay` leaves out
operations already taken back, the agent's own undos and operations whose
entries were all deleted since; `skipped` names only entries that still
exist.

## `timer` (changed internally)

`stop`, `switch` book through `entry-store` (`via: 'timer'`); `undoSwitch`
deletes through it (logged `deleted`, `via: 'timer'`). Inputs and outputs
unchanged.

## `org` settings (form action, changed)

`/settings` named action `?/agent` accepts `agentAccess` (boolean) and
`agentWriteWindowMax` (0–90) for team organisations; guarded by
`WRITE_GUARDS` (`settings:manage`). Lowering the ceiling takes effect at each
key's next call.

## Admin settings (form action, changed)

`/admin/settings` accepts `mcpEnabled` (boolean) into `platform_settings`.
