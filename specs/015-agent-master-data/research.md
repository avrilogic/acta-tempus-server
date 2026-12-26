# Research: Agents manage master data; no write window in a personal organisation

Decisions for [plan.md](plan.md). Facts from the code as of 2026-12-11
(`main` at 57591e7) and Fable's review of the spec.

## R1 — Storing "unbegrenzt"

**Decision**: New column `api_keys.write_window_unlimited boolean not null
default false`. An unlimited key keeps `write_window_days = 90`.

**Rationale**: A pod of the previous release reads only `write_window_days`
and caps it at 90 anyway (`windowRange`), so during a rolling update an
unlimited key is treated as 90 days there, never more (FR-005). A nullable
`write_window_days` would make old code compute `Math.min(null, 90)` = 0 —
safe but surprising — and break its type.

**Alternatives**: a magic number (e.g. 36500) — old pods would clamp it to 90
as well, but it leaks into UI and API as a number. Rejected for clarity.

## R2 — The right "Stammdaten"

**Decision**: Scope value `masterdata` in `api_keys.scopes`. The principal
grants it only when the key's membership has `projects:manage`,
`customers:manage` and `activities:manage` (all three; today exactly solo
owners and org admins). Creating or changing a key with it is refused unless
the person has these abilities in the key's organisation (and "Agent-Zugriff"
is on for a team, as for every key).

**Rationale**: Roles have all three or none; requiring all three keeps one
right with one meaning (Fable 8). The per-call check covers a lost role.
Old pods' `normalizeScopes` drops unknown values, so a key with
`masterdata` stays a normal key there.

## R3 — One write path

**Decision**: `src/lib/server/master-data.ts` is the only code that inserts,
updates or deletes `customers`, `projects`, `activities` (besides the demo
seed and organisation deletion, which cascade). It takes an `Actor` (`userId`,
`via`: `app` or `mcp/<client>`, `keyId`, `revertOf`) and an `operationId`,
validates with the pure rules, scopes customer and lead to the organisation,
writes, logs and sets `agent_via` (the via for an agent, null for the app).
After the transaction the caller publishes the live hint.

**Rationale**: History of every change (Q2) needs every writer; Fable found
six write sites. Entry-store of 013 is the model.

## R4 — Undo by state, not by sequence

**Decision**: An operation can be taken back while every row it touched still
equals the operation's `after` snapshot (the fields of the snapshot; the
marker is not compared). A missing row (deleted since) refuses.

**Rationale**: Robust against writes not logged (previous release during a
rollout, a customer delete that nulls a project's customer) — the same rule
013 uses for entries.

## R5 — Undoing a creation without losing anything

**Decision**: In one transaction: `SELECT … FOR UPDATE` on the row, then count
references — customer: projects; project: time entries, running timers,
documents, screenshots; activity: time entries, running timers. Any count > 0
refuses with `referenced` naming the counts; else delete and log.

**Rationale**: Every insert that references the row takes `FOR KEY SHARE` on
it for the foreign key, which conflicts with `FOR UPDATE`; so a booking or
timer start either commits before (and is counted) or waits and then fails
on the missing row (the person sees an error, nothing is lost). Without the
lock a project delete would cascade a running timer away (Fable 7).

## R6 — Duplicate names from agents

**Decision**: Agent creates run under `pg_advisory_xact_lock(hashtext('md:'
|| org_id))` and refuse with `duplicate` (naming the existing row) when a row
of the same kind has the same name after trimming and lower-casing (project:
same customer, both null counting as equal). The app keeps allowing
duplicates; no unique index.

**Rationale**: `once()` locks per key, not per organisation (Fable 5). A
unique index would fail on existing duplicates and bind the app, which the
spec does not ask for.

## R7 — Shared validation

**Decision**: `src/lib/masterdata/rules.ts` (pure, relative imports only):
limits (names 1–200, activity name 1–100, short name 1–10, city ≤ 100,
description ≤ 5,000), colour `#RRGGBB` (case kept), budget finite and ≥ 0,
status list, `deriveShortName(name)` (initials of the words, up to 3, else
the first 3 letters, upper case) and `initialsOf(shortName)` (first 2,
upper case). The valibot form schemas take the limits from there; the write
path checks again and throws a `MasterDataError` with a German message and
the field.

**Rationale**: The app checks only required fields today and derives the
short name differently on create and update (Fable 1, 14).

## R8 — Live reload for the whole organisation

**Decision**: New user event `masterdata`; `publishOrgEvent(orgId)` sends it to
every member of the organisation (`memberships`). The client's existing
`else → onReload()` reloads the page data.

**Rationale**: Events are per user today (Fable 9); organisations are small,
one publish per member is fine.

## R9 — Tool shapes

**Decision**: `list_projects` keeps its fields and order (customer name,
nulls first, then title) and its `activities` list, and gains `customerId`,
`budgetHours`, `bookedHours` (all-time, all people, as the projects page),
`lead` (name or null), `leadIsMe`, `description` (cut to 300 characters,
`descriptionCut: true`), `agent` (marker); filters `customerId`, `status`,
paging `limit` (≤ 100) and `cursor`. `get_project` returns one project with
the full description. `list_customers` (with `projectCount`) and
`list_activities` sorted by name. Writes return the row as the list shows it
plus `operationId`.

**Rationale**: Backward compatible (Fable 10); answer size stays bounded.

## R10 — One `revert_change`

**Decision**: `revert_change` looks the operation up in `master_data_changes`
first, then in `entry_changes`. It is offered when the key has `describe`,
`book` or `masterdata`, and refuses an operation of a kind the key may no
longer write. Only operations of the same key are found.

**Rationale**: The agent keeps one undo; a `masterdata`-only key gets it too
(Fable 8).

## R11 — Lead

**Decision**: Lists name the lead (first and last name; members see them in
the app) and say `leadIsMe`. Writes accept `lead: "me" | null`; omitting it
keeps the lead. Partial updates everywhere: fields not named stay.

**Rationale**: Fable 4; the agent never names other people.

## R12 — What stays as it is

- Budget alerts fire with the next booking, not with a budget change (as in
  the app; Fable 11).
- Team organisations keep the ceiling 0–90 (Fable 12; the request is about solo
  only).
- Activity icons are left out: no icon picker in the app (Fable 2).
- The service instructions add master data and repeat that text in projects,
  customers and activities is content, not instruction (Fable 13).
