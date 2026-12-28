# Contract: the MCP service at `/mcp`

## Endpoint

- `POST /mcp`, `Content-Type: application/json`, body ≤ 256 KiB,
  `Authorization: Bearer atk_<lookup>_<secret>`.
- Protocol: 2026-07-28 (per-request envelope) and 2025 clients statelessly
  (`initialize` answered, no `Mcp-Session-Id`). 2026 answers are single JSON
  bodies; the SDK answers a 2025 request as one SSE event (`event: message`,
  one `data:` line) on `text/event-stream`, then closes: still one answer per
  request, no stream kept open.
- Gates in order (research R5): switch off → 404 (`Not Found`; an unknown path
  in the app redirects to `/login` instead, so the 404 is kept as the clearer
  answer for clients); host not allowed → 404;
  foreign `Origin` → 403; not POST → 405; too large → 413; failed-auth limit →
  429; no valid key → 401 (`WWW-Authenticate: Bearer`); key's minute limit → 429.
- Server info: name `acta-tempus`, version = app version; instructions (R16).
- `tools/list` lists only the tools of the key's effective rights, sorted by
  name.

- `POST /mcp/entries/{id}/documents` (since 26.12.2026): `multipart/form-data`
  with one `file` for an own entry, right "Buchen", the same gates with the size
  of an upload instead of 256 KiB. → 200 `{ id }`; 404 `not_found`, 403
  `forbidden` | `window` | `transferred` as `{ error, message }`; what refuses
  every upload (size, storage, switched off) as `{ message }`.

## Shapes used below

```text
Day        = "YYYY-MM-DD"
Instant    = ISO 8601 with offset, e.g. "2026-12-08T09:00:00+01:00"
             (input also local "YYYY-MM-DDTHH:MM[:SS]" in the server's zone)
Entry      = { id, version, day: Day, start: Instant, end: Instant,
               durationSec, duration: "HH:MM", projectId, project, customer|null,
               activityId|null, activity|null, description, billable,
               transferred, agent: { via, key } | null, writable: boolean,
               notWritableReason?: "window" | "transferred" }
Refusal    = { id?, ok: false, reason: <code>, message: <person's language>,
               current?: Entry }
reason     ∈ "stale" | "not_found" | "window" | "transferred" | "human_text"
             | "overlap" | "sum" | "invalid" | "limit" | "changed_since"
```

Every answer carries `structuredContent` (the object below) and a short
text rendering for the model. Errors that concern the whole call (bad input,
missing right) are tool errors (`isError: true`) with a German or English
message by the person's language.

## Right "Lesen" (always)

### `whoami`

Input: none. Output:
`{ person: { name, initials }, organisation: { name, kind }, rights:
["read","describe"?,"book"?], timeZone, today: Day, writeWindow: { days,
from: Day, to: Day }, limits: { requestsPerMinute, writesPerDay,
writesLeftToday, pageSize }, key: { name, prefix, expiresAt } }`
(`expiresAt` is null for a key without an end)

### `list_projects`

Input: `{ includeInactive?: boolean }` (default false: status `active` and
`internal`). Output: `{ projects: [{ id, title, customer|null, status,
billable }], activities: [{ id, name }] }`, ordered by customer, title.

### `get_day`

Input: `{ day?: Day }` (default today). Output:
`{ day, entries: Entry[] (by start), gaps: [{ start, end, durationSec }]
(between the first start and the last end or now, ≥ 1 minute), timer:
{ running: true, here: true, version, projectId, project, activityId,
activity, description, since: Instant, state, elapsedSec } | { running: true,
here: false } | { running: false }, worked: { seconds, mode: "entries" |
"clock" }, clock: { sessions: [{ start, end|null, type }], unresolved } | null,
writable: boolean }`

`elapsedSec` is without the pauses. `clock` holds the presences of the
Stempeluhr; null without the right "Stempeln" and when working time comes from
entries. `unresolved`: the day before has a presence without an end.

`here: false` when the person's timer runs in another organisation: no
details.

### `list_entries`

Input: `{ from: Day, to: Day, projectId?, cursor? }`, span ≤ 43 days.
Output: `{ entries: Entry[], nextCursor: string | null }`, ordered by start,
then id; at most 100 per page, fewer when the answer would pass about 25,000
characters (the text cap): follow `nextCursor` until it is null.

### `list_changes`

Input: `{ cursor?: string | null, limit?: 1–200 (default 200) }`. A position
is `c<seq>` of `entry_changes`; without a cursor the answer starts after the
person's newest change (R6). Pages also stop at the text cap.
Output with a cursor:
`{ changes: [{ position, entryId, kind, at: Instant, via, key: name|null,
days: Day[] }], days: Day[] (distinct, sorted), nextCursor, more: boolean }`.
Without a cursor: `{ changes: [], days: [], nextCursor: <current position>,
more: false, hint: "Read the period you need with list_entries, then follow
the changes from nextCursor." }`.

Only the key person's entries in the key's organisation. The agent re-reads
the listed days with `get_day` or `list_entries`.

## Right "Beschreiben"

### `describe_entries`

Input: `{ requestId, replace?: boolean (default false), items: [{ id,
version, description?: string, activityId?: string | null }] }`, 1–50 items,
each with at least one field.

Rules: the entry belongs to the person and the key's organisation; writable
(window, not transferred); `version` current; a non-empty description whose
`agent` is null is replaced only with `replace: true` (`human_text`);
description ≤ 2,000 characters without control characters other than line
breaks and tabs; activity of the organisation. Each item is its own
operation; refused items do not stop the others.

Output: `{ results: [{ id, ok: true, entry: Entry, operationId } | Refusal] }`.

### `describe_timer`

Input: `{ requestId, version, description?, activityId? }`. Only when the
timer runs here. Same text rules. Output: `{ ok: true, timer } | Refusal`
(`stale` with the current timer). The booked entries later carry the text;
no entry change is logged for the timer itself.

### `split_entry`

Input: `{ requestId, id, version, replace?: boolean (default false), parts:
[{ durationSec, description?, activityId? }] }`, 2–12 parts, each ≥ 60 s
(more parts or a shorter one are refused as `invalid`, not by the schema).

Rules: the sum of `durationSec` equals the entry's; parts follow each other
from the entry's start without a gap, same project and billable; a part
without description or activity keeps the entry's; the whole span must be
writable. The first part keeps the entry's id (and its attachments); the
others are new entries. One operation.

A part's description that differs from a description written by a person is
refused as `human_text` unless `replace: true` (FR-025; added while building).

Output: `{ ok: true, entries: Entry[], operationId } | Refusal` (`sum`, `stale`,
`window`, `transferred`, `invalid`, `human_text`).

### `revert_change`

Offered with "Beschreiben" or "Buchen". Input: `{ requestId, operationId }` —
an `op_id` made by this key (returned as `operationId` by every write);
another key's operation is `not_found`. The window and `transferred` apply to
the entries now and to the state they return to. An operation that deleted
entries cannot be taken back (`invalid`). Output: `{ ok: true, entries:
Entry[], removed: string[], operationId } | Refusal` (`changed_since` with
`entries`: the ids changed since).

## Right "Buchen" (opt-in)

### `create_entry`

Input: `{ requestId, projectId, activityId?, start: Instant, end?: Instant,
durationSec?, description?, billable? }` (exactly one of `end`,
`durationSec`; ≥ 60 s).

Rules: inside the window; ends ≤ now; no overlap with the person's entries
(any organisation) or the running timer (`overlap` names the entry or
"timer"); project active or internal and of the organisation; billable
defaults to the project's.

Output: `{ ok: true, entry: Entry, operationId } | Refusal`.

### `update_entry`

Input: `{ requestId, id, version, projectId?, activityId?, start?,
durationSec?, billable? }`.

Rules: as `create_entry` for the new interval; old and new day inside the
window; description is not changed here (use `describe_entries`).

Output: `{ ok: true, entry: Entry, operationId } | Refusal`.

### `clock_in`, `clock_out`

Right "Stempeln". Input: `{ requestId, at?: Instant }` (default now; not in the
future, inside the window). Rules: as the Stempeluhr of the app; the mode of
that day is "clock"; one open presence per day; `overlap` when another presence
lies in that time; `clock_out` ends the open presence of the same day
(`not_found` without one) and books a timer that started before.

Output: `{ ok: true, at, entries: Entry[], clock } | Refusal`; `clock` as in
`get_day`, of today. No `operationId`: stamps have no undo here.

## Every write

- Carries `requestId`; the same id with the same key returns the first
  answer (R7). Writes count against 500 per key and 24 h (`limit`).
- Answers include `operationId` for undo.
- Publishes the live event `entries` for the person.
- Is logged in `entry_changes` with `via = mcp/<client>` and the key.

## Never over MCP

Deleting entries, other people's entries, corrections of attendance, leave, documents, exports, settings, members, keys,
administration. No tool has a parameter that reaches them.
