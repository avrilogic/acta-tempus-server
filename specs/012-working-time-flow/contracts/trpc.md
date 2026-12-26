# Contract: tRPC procedures

New and changed procedures of `src/lib/server/trpc/routers/`. Errors use
`error(status, message)` from `trpc/init.ts` with German messages, like the
existing routers. Every ID from the client is scoped to `ctx.user.orgId`.

## `timer` (changed router)

| Procedure                | Input → Output                                                                                   | Errors                                                                                                                                |
| ------------------------ | ------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------- |
| `switch` **new**         | `{ version, projectId, activityId?, description?, billable? }` → `{ timer, entries, serverNow }` | 409 stale version ("Der Timer wurde inzwischen auf einem anderen Gerät geändert."); 403 project of another organisation; 404 no timer |
| `undoSwitch` **new**     | `{ version }` → `{ timer, serverNow }`                                                           | 409 "Rückgängig ist nicht mehr möglich." (stale version, no snapshot, expired, or a booked entry changed or deleted)                  |
| `stop` changed           | `{ version }` → `{ entry, entries, serverNow }`                                                  | as today                                                                                                                              |
| `pause` changed          | as today; appends the segment                                                                    | as today                                                                                                                              |
| `update` changed         | as today; a new `startedAt` moves the first segment (R2)                                         | 400 "Die Startzeit liegt nach der ersten Pause." when after the end of the first finished segment; others as today                    |
| `start`, `resume`, `get` | unchanged                                                                                        |                                                                                                                                       |

`switch` semantics (R1): books the current timer as one entry per segment
ending at `switchAt`, starts the new task at `switchAt`, stores the undo
snapshot. A switch to the running project books nothing and applies the
details like `update`; `entries` is then empty. Publishes `timer`; checks the
budget of the booked project.

`entries` items have the shape of `entries.list` rows. `entry` is the last
booked entry (the previous client reads only `entry`).

## `attendance` (changed router)

| Procedure                                 | Change                                                                                                                                                                                                                                                     |
| ----------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `history({ from, to, userId? })`          | optional `userId`: another member's days need `attendance:read:all` and membership (R13); days carry the new `AttendanceDay` fields; a day counts if `actualSec`, `targetSec`, `creditSec`, `presenceSec` or `entriesSec` is non-zero or it has an absence |
| `calendarMonth({ year, month, userId? })` | same `userId` rule and fields                                                                                                                                                                                                                              |
| `today()` **new**                         | `→ AttendanceDay` of today for the caller, with the running timer counted up to `serverNow`, plus `{ serverNow }`; used by the day summary and the day card                                                                                                |
| `clockIn`                                 | 409 "Die Arbeitszeit wird aus Zeiteinträgen erfasst." when today's mode is `entries` (R10)                                                                                                                                                                 |
| `clockOut`                                | also books a running or paused task timer of the organisation ending at the clock-out instant, same transaction (R9); returns `{ clockedOut, entries }`; publishes `timer` and `attendance`                                                                |

## `worktime` (changed router)

### Recording mode

| Procedure                                                                    | Who                                                       | What                                                                                                                                                       |
| ---------------------------------------------------------------------------- | --------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `recording.get({ userId? })`                                                 | self; `attendance:read:all` for others                    | `{ today: { mode, source, modelId, modelName }, organisation: Row[], person: AssignmentRow[] }`                                                            |
| `recording.setDefault({ validFrom, mode })`                                  | `attendance:manage:all`; owner of a personal organisation | upsert of the organisation row for that day                                                                                                                |
| `recording.deleteDefault({ id })`                                            | same                                                      | removes one organisation row                                                                                                                               |
| `recording.setPerson({ userId, validFrom, modelId, mode, createContract? })` | same rule as contracts (`mayManageContract`)              | upsert of the person's row for that day; `modelId` and `mode` may each be null; `createContract` also inserts a contract row with `contractDefaults` (R12) |
| `recording.deletePerson({ id })`                                             | same                                                      | removes one person row                                                                                                                                     |

`validFrom` is `YYYY-MM-DD`. Every change publishes `attendance` to the
affected people (the organisation default: to all members).

### Work-time models (team organisations, `settings:manage`)

| Procedure                                                               | What                                                                                                    |
| ----------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------- |
| `models.list()`                                                         | `{ id, name, mode (today), modes: Row[], weeklyHours, workDays, leaveDays, people }[]`, ordered by name |
| `models.create({ name, mode, weeklyHours?, workDays?, leaveDays? })`    | creates the model and its first mode row from 1970-01-01                                                |
| `models.update({ id, name?, weeklyHours?, workDays?, leaveDays? })`     | contract defaults never touch existing contracts (FR-018)                                               |
| `models.setMode({ id, validFrom, mode })` / `models.deleteMode({ id })` | the model's mode timeline; the last remaining row cannot be deleted                                     |
| `models.delete({ id })`                                                 | 409 "Noch N Personen sind diesem Modell zugeordnet." while assignment rows reference it                 |

Names are unique per organisation, case-insensitive (409 "Ein Modell mit
diesem Namen gibt es schon.").

### Contracts

| Procedure                                          | What                                                                                               |
| -------------------------------------------------- | -------------------------------------------------------------------------------------------------- |
| `contractDefaults({ userId?, validFrom })` **new** | `{ weeklyHours, workDays, leaveDays, source }` (R12); same access as `contractsForUser` for others |
| `upsertContract`, `deleteContract`                 | unchanged                                                                                          |

## Live events

| Write                                                         | Event(s)                             |
| ------------------------------------------------------------- | ------------------------------------ |
| `timer.switch`, `timer.undoSwitch`                            | `timer`                              |
| `attendance.clockOut` with a task                             | `timer`, `attendance`                |
| `worktime.recording.*`, `models.setMode`, `models.deleteMode` | `attendance` to each affected person |

## Abilities

No new abilities. Person and default modes follow `mayManageContract`
(`attendance:manage:all`, or the owner of a personal organisation for
themselves); models need `settings:manage` and a team organisation; reading
another person's days needs `attendance:read:all`.
