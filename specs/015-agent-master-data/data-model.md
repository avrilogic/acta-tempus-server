# Data Model: Agents manage master data

Migration `drizzle/0011_agent_master_data.sql`, expand only (the previous
release keeps working: it ignores the new columns and table).

## `api_keys` (changed)

| Column                   | Type                         | Notes                                                                 |
| ------------------------ | ---------------------------- | --------------------------------------------------------------------- |
| `write_window_unlimited` | boolean not null, def. false | Only in a personal organisation; `write_window_days` is then 90 (R1). |
| `scopes`                 | jsonb (unchanged)            | May now contain `masterdata` (R2).                                    |

Effective window: personal organisation and `write_window_unlimited` → none
(every past day); else `min(write_window_days, ceiling)` as in 013.

## `customers`, `projects`, `activities` (changed)

| Column      | Type      | Notes                                                                                     |
| ----------- | --------- | ----------------------------------------------------------------------------------------- |
| `agent_via` | text null | `mcp/<client>` of the agent that changed the row last; null after an app change (marker). |

## `master_data_changes` (new)

One row per changed customer, project or activity per operation.

| Column      | Type                                    | Notes                                                          |
| ----------- | --------------------------------------- | -------------------------------------------------------------- |
| `seq`       | bigserial PK                            | Order of writing.                                              |
| `op_id`     | text not null                           | One operation = one tool call or form action (`newId('op')`).  |
| `org_id`    | text not null → organizations (cascade) |                                                                |
| `entity`    | text not null                           | `customer`, `project`, `activity` (check).                     |
| `row_id`    | text not null                           | No foreign key: the row may be deleted.                        |
| `kind`      | text not null                           | `created`, `updated`, `deleted` (check).                       |
| `at`        | epoch ms not null                       |                                                                |
| `actor_id`  | text null → users (set null)            | Who; null for rows created by the system (default activities). |
| `via`       | text not null                           | `app` or `mcp/<client>`.                                       |
| `key_id`    | text null → api_keys (set null)         | The agent's key.                                               |
| `revert_of` | text null                               | The `op_id` this write took back.                              |
| `before`    | jsonb null                              | Snapshot before (null for `created`).                          |
| `after`     | jsonb null                              | Snapshot after (null for `deleted`).                           |

Indexes: `(entity, row_id, seq)`, `(op_id)`, `(org_id, seq)`, `(key_id, at)`.

### Snapshots

- **Customer**: `name`, `shortName`, `city`, `color`, `initials`, `agentVia`
- **Project**: `title`, `customerId`, `status`, `budgetHours`, `billable`,
  `lead`, `description`, `agentVia`
- **Activity**: `name`, `color`, `icon`, `agentVia`

`agentVia` is restored by an undo but not compared (R4).

### Rules

- `kind = updated` with `before` equal to `after` (all compared fields) is not
  written: a save without a change leaves no row.
- A customer delete nulls `projects.customer_id` (foreign key); the write path
  logs an `updated` row for each such project first (same operation).
- Undo (agent operations only, `via` starts with `mcp/`): every row of the
  operation must equal its `after` (or exist for `created`); `created` rows
  are deleted when nothing refers to them (R5), `updated` rows get `before`.
  The undo is a new operation with `revert_of`. `deleted` rows are never
  recreated.

## Pure rules (`src/lib/masterdata/rules.ts`)

| Field                 | Rule                                                                   |
| --------------------- | ---------------------------------------------------------------------- |
| customer `name`       | trimmed, 1–200                                                         |
| customer `shortName`  | trimmed, 1–10; empty → `deriveShortName(name)`                         |
| customer `city`       | trimmed, ≤ 100                                                         |
| `color`               | `#RRGGBB`                                                              |
| project `title`       | trimmed, 1–200                                                         |
| project `status`      | `active`, `paused`, `internal`, `done`                                 |
| project `budgetHours` | finite, ≥ 0, ≤ 1,000,000                                               |
| project `description` | ≤ 5,000                                                                |
| activity `name`       | trimmed, 1–100                                                         |
| duplicate key         | `trim().toLowerCase()` of the name (+ `customerId ?? ''` for projects) |
