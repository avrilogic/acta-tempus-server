# Implementation Plan: Working time and task timer as one flow

**Branch**: `012-working-time-flow` (on `main`) | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/012-working-time-flow/spec.md`
(clarified 2026-12-06: Q1 A, Q2 A, Q3 A)

## Summary

The task timer learns to switch: picking another project while it runs books
the current task up to that second and starts the next one at the same
instant, in one transaction on the timer row, with an undo kept on the server
for two minutes. When nothing runs, the start offers "ab HH:MM", the end of
today's last entry. The timer remembers its run segments, so a paused task is
booked as one entry per segment and pauses show as breaks.

Each person records working time in one of two modes, resolved per day from
three timelines: the person's own setting, their work-time model, the
organisation's default. In the mode "aus Zeiteinträgen" the working day comes
from the entries: union of intervals, first start, last end, breaks, ArbZG § 4
hints. In the mode "Stempeluhr" it comes from clocking in and out as today;
project entries are still possible but do not count. Target, credit and saldo
keep the day cost of specs/010 in both modes. The header shows exactly one
clock, the one of the mode, and the sidebar shows the day's balance without
buttons. Models carry contract defaults that prefill new contract rows. At
rollout every organisation switches to entries from that day; earlier days
keep counting from the Stempeluhr.

## Technical Context

**Language/Version**: TypeScript 5, Node 22 (as deployed)

**Primary Dependencies**: SvelteKit 2, Svelte 5 runes, tRPC v11 (superjson),
Drizzle ORM on `pg`, shadcn-svelte / bits-ui, svelte-sonner (toasts). No new
dependency.

**Storage**: PostgreSQL. One additive migration `0007_working_time.sql`:
two columns on `active_timers`, tables `work_models`, `recording_modes`,
`work_assignments`, two data rows per existing organisation
([data-model.md](data-model.md)).

**Testing**: Playwright: `e2e/worktime-rules.spec.ts` without a browser for
the pure modules (W1–W16), `e2e/api.spec.ts` for every procedure,
`e2e/working-time.spec.ts` and `e2e/timer-sync.spec.ts` in the browser; the
switch race also against `make cluster`.

**Target Platform**: Linux containers, ≥ 2 stateless replicas behind
round-robin (containers, k3s chart); browsers on desktop and phone.

**Project Type**: Web application (SvelteKit, server and client in one
project).

**Performance Goals**: A switch is one transaction of three statements; the
attendance history of 60 days adds one entries query per request (one
person's entries, indexed by user).

**Constraints**: Timer state stays in PostgreSQL (constitution I, IV);
rolling update with the previous release (expand only); German UI; dates
compared by day key in the server's `TZ`.

**Scale/Scope**: Small teams; a handful of models and mode rows per
organisation, resolved in memory per day.

## Constitution Check

_GATE: Must pass before Phase 0 research. Re-checked after Phase 1 design._

| Principle                | Touched | How it holds                                                                                                                                                                                                                                                                                                                      |
| ------------------------ | ------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| I. Stateless replicas    | yes     | Segments and the undo snapshot live on the `active_timers` row; modes and models in PostgreSQL; days computed per request. Concurrency through the row lock and the version condition, which hold across pods. Events stay hints (`timer`, `attendance`).                                                                         |
| II. Access on the server | yes     | `clockIn` refused in the entries mode (R10); modes follow `mayManageContract`, models `settings:manage` in team organisations, another person's days `attendance:read:all` plus membership (R11, R13). Every ID scoped to `ctx.user.orgId`; projects of a switch checked like `start`.                                            |
| III. Bookings never lost | yes     | A switch books and starts in one transaction or neither (R1). Undo deletes only entries that are unchanged since the switch, inside the lock (R3). Clock-out books a running task in the same transaction (R9). The migration only adds; a pause on an old pod falls back to today's single-entry booking (R2).                   |
| IV. Time is unambiguous  | yes     | Entries keep `startedAt` (epoch ms) and `durationSec`; the switch instant is aligned to whole seconds so entries touch exactly (R1). `valid_from` columns are `day()` compared by `dateKey()`; the rollout row uses `now()` for that reason (R5). The working day clips intervals at local midnights computed on the server.      |
| V. Tests drive the flows | yes     | W1–W16 without a browser; `api.spec.ts` covers `timer.switch/undoSwitch/stop`, `attendance.*`, `worktime.recording/models/contractDefaults` with permissions; browser tests for switch, gapless start, attendance in both modes, settings; `timer-sync.spec.ts` for a switch across devices; the switch race against the cluster. |
| VI. German UI            | yes     | New keys `recording.*`, `models.*`, `timer.switch.*`, `worktime.day.*` in `de` and `en`; server errors German. Components from shadcn-svelte; dates through `$lib/components/datetime`; new IDs from `newId()`; list queries ordered.                                                                                             |

No deviations. Re-check after Phase 1: the design keeps every row above; the
one behaviour change of an existing flow (a timer start can no longer be
moved past its first pause, R2) is a refusal with a message, not a loss.

## Decisions

The reasoning and the alternatives are in [research.md](research.md).

- **D1 Switch (R1)**: `timer.switch` locks the timer row by version, books,
  and turns the row into the next task in place. Same project: an edit.
- **D2 Segments (R2)**: `active_timers.segments`; booking writes one entry
  per segment; fallback to one entry when the sum disagrees; start shifts
  move the first segment.
- **D3 Undo (R3)**: snapshot in `active_timers.undo`, 120 s on the server,
  10 s toast; refused once an entry or the timer changed.
- **D4 Modes (R4, R5)**: `recording_modes` (organisation and model
  timelines), `work_assignments` (person rows with model and own mode),
  resolved per day by `src/lib/worktime/mode.ts`; rollout rows `clock` 1970
  and `entries` now; no rows → `entries`.
- **D5 Working day (R6)**: `src/lib/worktime/day.ts` for both modes;
  `buildAttendanceDay` takes `actualSec` from the day's mode and keeps
  specs/010 D1 for target, credit, saldo.
- **D6 One clock (R7, R8)**: `HeaderClock` → `TaskTimer` or `PresenceClock`;
  `DaySummary` in the sidebar; picking a project while a timer runs switches;
  "ab HH:MM" next to the play button.
- **D7 Clock-out books the task (R9)**; **D8 the server enforces the mode
  (R10)**; **D9 access (R11)**; **D10 contract defaults (R12)**; **D11 admin
  view of a member's days (R13)**; **D12 live updates (R14)**.

## Project Structure

### Documentation (this feature)

```text
specs/012-working-time-flow/
├── spec.md
├── plan.md              # this file
├── research.md          # R1–R15
├── data-model.md        # migration 0007, derived values
├── quickstart.md        # manual checks, W1–W16, test commands
├── contracts/
│   ├── trpc.md          # procedures, errors, events
│   └── ui.md            # components, test hooks
├── checklists/requirements.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
drizzle/0007_working_time.sql (+ meta)              # D2, D3, D4 tables and rollout rows
src/lib/server/db/schema.ts                         # activeTimers.segments/undo, workModels, recordingModes, workAssignments
src/lib/server/db/seed.ts                           # demo models, kai/mira/lina entries, finn clock
src/lib/worktime/intervals.ts                       # union, clip, gaps (pure, relative imports)
src/lib/worktime/day.ts                             # D5 working day and hints (pure)
src/lib/worktime/mode.ts                            # D4 resolution (pure)
src/lib/worktime/segments.ts                        # D1/D2 booking segments, switch instant, shift (pure)
src/lib/worktime/contract-defaults.ts               # D10 (pure)
src/lib/server/worktime.ts                          # load mode rows, entry intervals, attendanceDays() for router + layout
src/lib/server/timer-booking.ts                     # bookTimer(tx, row, endAt): stop, switch, clock-out
src/lib/server/attendance.ts                        # buildAttendanceDay with mode and working day
src/lib/server/trpc/routers/timer.ts                # switch, undoSwitch, stop/pause/update with segments
src/lib/server/trpc/routers/attendance.ts           # today, history/calendarMonth userId, clockIn/clockOut, recording.*, models.*, contractDefaults
src/lib/types.ts                                    # AttendanceDay fields, TimerState unchanged, RecordingMode types
src/routes/+layout.server.ts                        # today's mode and day via worktime.ts
src/routes/+layout.svelte                           # HeaderClock, DaySummary instead of inline stopwatch and StempeluhrWidget
src/lib/stopwatch.svelte.ts                         # switch, undo, stop with entries, refreshAll on booking snapshots
src/lib/timer-actions.ts                            # switchTask, startFromLastEnd, undo toast
src/lib/datetime.ts                                 # lastBookingEnd(…, notBefore)
src/lib/components/clock/HeaderClock.svelte         # new
src/lib/components/clock/TaskTimer.svelte           # extracted from the layout + switch + "ab HH:MM"
src/lib/components/clock/PresenceClock.svelte       # Stempeluhr in the header, task line, menu, open-record dialog
src/lib/components/DaySummary.svelte                # replaces StempeluhrWidget in the nav
src/lib/components/TimerDialog.svelte, src/lib/appstate.svelte.ts   # mode 'switch'
src/lib/attendance.svelte.ts                        # today's day from attendance.today
src/routes/attendance/+page.svelte                  # both modes, hints, other source, ?user=
src/lib/components/calendar/CalendarMonth.svelte    # saldo per day from the counted source (unchanged API)
src/lib/components/worktime/RecordingSettingsCard.svelte, WorkModelDialog.svelte,
    RecordingDialog.svelte, RecordingCard.svelte    # US4
src/routes/settings/worktime/+page.svelte           # RecordingSettingsCard
src/routes/settings/users/+page.svelte              # column "Erfassung", contract prefill
src/routes/+page.svelte                             # dashboard task timer only in the entries mode
src/lib/components/WorkContractsPanel.svelte        # prefill from contractDefaults
src/lib/i18n/messages/{de,en}.ts                    # recording.*, models.*, timer.switch.*, worktime.day.*
e2e/worktime-rules.spec.ts, e2e/working-time.spec.ts, e2e/api.spec.ts, e2e/timer-sync.spec.ts
docu: CLAUDE.md (key files, e2e list), specs/README.md
```

`StempeluhrWidget.svelte` is deleted once `PresenceClock` and `DaySummary`
replace it; its clock logic moves into `PresenceClock`.

**Structure Decision**: one SvelteKit project as today. Pure rules under
`src/lib/worktime/` with relative imports only, so Playwright loads them
without the SvelteKit aliases (same pattern as `src/lib/leave/`). Server
loading in `src/lib/server/worktime.ts`; the attendance router keeps the
`worktime` sub-router where contracts and special days already live.

## Delivery

Each step is deployable on its own and leaves the suite green.

1. **Foundation** (no visible change): migration `0007`, schema, seed, the
   pure modules with W1–W16, `worktime.ts` loaders, `timer-booking.ts` with
   segments (stop and pause book and record segments), `worktime.recording.*`
   and `models.*` as API, `contractDefaults`.
2. **US1 + US2** (P1): `timer.switch`, `undoSwitch`, `TaskTimer` extracted
   with switching from the picker, toast with undo, `TimerDialog` mode
   `switch`, "ab HH:MM"; `timer-sync.spec.ts` switch across devices; race
   against the cluster.
3. **US3 + US5** (P1/P2): the day's mode drives the header (`HeaderClock`),
   the sidebar (`DaySummary`) and the attendance views; working day from
   entries with hints; `attendance.today`; `clockIn` refused in the entries
   mode; `PresenceClock` with the task line; clock-out books the task;
   projects-over-presence hint. Existing attendance API tests run as `finn`
   or set the mode first.
4. **US4** (P2): settings UI for the default, models and person rows;
   contract prefill in both dialogs; profile card for personal
   organisations; admin view `/attendance?user=`.

Step 3 is the one people notice: from then on the overtime account counts their
entries. Steps 3 and 4 can ship together.

## Coverage

| Requirement    | Implementation                                 | Test                                                     |
| -------------- | ---------------------------------------------- | -------------------------------------------------------- |
| FR-001, FR-002 | D1, `timer.switch`, `TaskTimer` picker         | api: switch, parallel switch; working-time: switch       |
| FR-003         | D3, `undoSwitch`, `timer-actions.ts` toast     | api: undoSwitch cases; working-time: undo                |
| FR-004         | D12, `timer` event                             | timer-sync: switch on desktop shows on phone             |
| FR-005, FR-006 | D6, `lastBookingEnd`, `startFromLastEnd`       | W15; working-time: "ab HH:MM"                            |
| FR-007, FR-008 | D5, `worktime.ts`, attendance page             | W1–W3; api: history in entries mode; working-time: page  |
| FR-009         | `buildAttendanceDay` unchanged target/credit   | api: leave day in entries mode balances to 0             |
| FR-010         | D5 hints                                       | W4–W8; working-time: hint chip                           |
| FR-011, FR-014 | D6, D8                                         | api: clockIn 409; working-time: one clock per mode       |
| FR-012, FR-015 | D4, `recording.*`, `models.*`                  | W10–W11; api: recording and models                       |
| FR-013         | D9                                             | api: permission matrix                                   |
| FR-016         | D4 rollout rows                                | W12; manual check 6 in quickstart                        |
| FR-017         | D11                                            | api: history userId 200/403; working-time: member picker |
| FR-018         | D10                                            | W16; api: contractDefaults; working-time: prefilled row  |
| FR-019         | `PresenceClock` task line, timer from its menu | working-time: finn starts a task                         |
| FR-020         | D5 `projectsOverPresence`                      | W9; working-time: hint                                   |
| FR-021         | D7                                             | api: clockOut books task; working-time: finn clocks out  |

## What building taught (2026-12-06)

- `timer-start-now` was taken by the dialog's quick choice: the header's play
  buttons are `timer-play` and `timer-play-last-end`.
- A personal organisation sets its mode in the recording card on
  `/settings/worktime` (its default is the owner's mode); the planned profile
  card was not needed.
- The dashboard's large task timer would be a second clock in the clock mode;
  it shows only in the entries mode. `/attendance` is titled "Arbeitszeit".
- An asynchronous contract prefill overwrote values typed meanwhile (the leave
  test caught it): only a model's defaults are applied that way; the current
  row and the organisation's values stay synchronous.
- A switch within the first second books nothing (segments shorter than a
  second are dropped), and the undo of such a switch has no entry to remove.

## Complexity Tracking

No constitution violations to justify.
