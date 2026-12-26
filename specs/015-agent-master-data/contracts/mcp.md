# MCP contract changes (specs/015)

Everything else as in specs/013 `contracts/mcp.md`. Refusals keep their shape
(`{ ok: false, reason, message, … }`); new reasons `duplicate` and
`referenced`.

## `whoami` (changed)

```json
"writeWindow": { "days": 14, "unlimited": false, "from": "2026-11-27", "to": "2026-12-11" }
"writeWindow": { "days": null, "unlimited": true, "from": null, "to": "2026-12-11" }
```

`rights` may contain `masterdata`.

## Read (every key)

### `list_projects` (extended, backward compatible)

Input: `includeInactive?` (as before), `customerId?`, `status?`
(`active|paused|internal|done`, overrides `includeInactive`), `limit?` (1–100),
`cursor?`. Without `limit` and `cursor` every project comes at once, as
before (Fable's review of the build); with them, pages.

Each project: `id, title, customer, status, billable` (as before) plus
`customerId, budgetHours, bookedHours, lead, leadIsMe, description,
descriptionCut, agent` (`{ via }` or null). Order as before. Answer also has
`activities` (as before) and `nextCursor` (null at the end or without paging).

### `get_project`

Input `projectId`. One project as above with the full description.

### `list_customers`

Customers sorted by name: `id, name, shortName, city, color, projectCount,
agent`.

### `list_activities`

Activities sorted by name: `id, name, color, agent`.

## Write (right `masterdata`)

Every write: `requestId` (as in 013: idempotent, counts in the daily budget),
answer `{ ok: true, <row>, operationId }`. Partial: fields not given stay.

| Tool              | Input                                                                                                                                               |
| ----------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| `create_customer` | `name`, `shortName?`, `city?`, `color?`                                                                                                             |
| `update_customer` | `customerId`, `name?`, `shortName?`, `city?`, `color?`                                                                                              |
| `create_project`  | `title`, `customerId?` (null = none), `status?` (default active), `budgetHours?`, `billable?` (default true), `lead?` (`"me"`/null), `description?` |
| `update_project`  | `projectId` + any of the create fields                                                                                                              |
| `create_activity` | `name`, `color?`                                                                                                                                    |
| `update_activity` | `activityId`, `name?`, `color?`                                                                                                                     |

Refusals: `invalid` (field and rule), `not_found` (ID not in the
organisation), `duplicate` (with the existing row; creates only), `limit`.

## `revert_change` (changed)

Offered with `describe`, `book` or `masterdata`. Finds the key's own
operation on entries or master data. Master data: `changed_since` (a row was
changed or deleted since: a later change of the row that still stands blocks
it even when the row looks as the operation left it; a later operation that
was taken back, and its undo, do not), `invalid` (not an agent's operation, or
itself an undo: there is no redo), `referenced` (a created row is in use; `detail`
names the counts). Answer for master data: `{ ok: true, customers?, projects?,
activities?, removed: [{ entity, id }], operationId }`.

## Instructions (changed)

The first line names master data as well ("…on that person's own time
entries and, with the master-data right, the organisation's customers,
projects and activities"); a line on the master-data tools (partial updates,
duplicates refused, nothing deleted, undo with `revert_change`); the content
line covers activities and descriptions.
