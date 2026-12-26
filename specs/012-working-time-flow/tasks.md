# Tasks: Working time and task timer as one flow

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md),
[data-model.md](data-model.md), [contracts/](contracts/),
[quickstart.md](quickstart.md) · **Status**: built 2026-12-06 (T001–T059); local suite 141/141; switch race, sync and browser tests green on the two-replica cluster

**Tests**: required by the constitution (V): every phase starts with its
tests, which fail until the phase is built.

**Organization**: by user story. Delivery follows the plan: Setup +
Foundation (step 1, no visible change), US1 + US2 (step 2), US3 + US5 (step
3), US4 (step 4). `[P]` = different files, no dependency on an open task of
the same phase.

## Phase 1: Setup (schema and migration)

**Purpose**: the tables and columns every story builds on.

- [x] T001 Schema in `src/lib/server/db/schema.ts`: `activeTimers` + `segments: jsonb('segments').notNull().default([])` ("finished run segments [[startMs, endMs], …]") and `undo: jsonb('undo')` (snapshot of R3, null otherwise); new tables `workModels` (`id`, `org_id → organizations (cascade)`, `name text not null`, `weekly_hours`, `work_days` JSON ISO weekdays, `leave_days` — each "null = organisation's", `created_by → users (set null)`, `created_at`, `updated_at`, "unique (org_id, lower(name))"), `recordingModes` (`id`, `org_id → organizations (cascade)`, `model_id → work_models (cascade)` "null = the organisation's default", `valid_from day not null`, `mode text not null`, "check (mode in ('entries', 'clock'))", "unique (org_id, valid_from) where model_id is null", "unique (model_id, valid_from) where model_id is not null"), `workAssignments` (`id`, `org_id → organizations (cascade)`, `user_id → users (cascade)`, `valid_from day not null`, `model_id → work_models (restrict)` "null = no model from this day", `mode text` "null = follow the model / the default", "check (mode is null or mode in ('entries', 'clock'))", "unique (org_id, user_id, valid_from)", "index (org_id, model_id)")
- [x] T002 Generate `drizzle/0007_working_time.sql` with `npm run db:generate` (commit the meta files) and add by hand, for every existing organisation, `recording_modes` rows `('rm_legacy_' || id, id, null, to_timestamp(0), 'clock', …)` and `('rm_rollout_' || id, id, null, now(), 'entries', …)` (R5); apply with `npm run db:migrate` and run the drift check
- [x] T003 [P] Types in `src/lib/types.ts`: `RecordingMode = 'entries' | 'clock'`, `ModeSource = 'person' | 'model' | 'organisation' | 'default'`, `WorkModel`, `RecordingRow`, `AssignmentRow`, `DayHint = 'break' | 'continuous' | 'openTimer' | 'projectsOverPresence'`; `AttendanceDay` + `mode`, `modeSource`, `modelName`, `presenceSec`, `entriesSec`, `blocks`, `firstStart`, `lastEnd`, `breakSec`, `hints` (data-model.md)

**Checkpoint**: migration applies on a copy of the production schema; `npm run check` green.

---

## Phase 2: Foundational (pure rules, booking, mode API)

**Purpose**: rules and server pieces all stories use. No visible change.

**⚠️ CRITICAL**: no story work before this phase is done.

- [x] T004 Test `e2e/worktime-rules.spec.ts` (no browser, run with `E2E_BASE_URL=http://localhost:1`): W1–W16 of quickstart.md against `src/lib/worktime/*.ts`
- [x] T005 [P] Test `e2e/api.spec.ts`: `timer.stop` after a pause returns two entries with `entry` = the last; the existing paused-shift test still passes through the single-entry fallback; `timer.update` with a start after the first pause → 400 "Die Startzeit liegt nach der ersten Pause."
- [x] T006 [P] Test `e2e/api.spec.ts`: `worktime.recording.get/setDefault/deleteDefault/setPerson/deletePerson`, `worktime.models.list/create/update/setMode/deleteMode/delete`, `worktime.contractDefaults` — happy paths, duplicate model name 409, delete of a used model 409 "Noch N Personen …", permission matrix orgadmin / member / solo (R11)
- [x] T007 [P] `src/lib/worktime/intervals.ts`: union of `[start, end)` intervals, clip to a range, gaps; relative imports only
- [x] T008 `src/lib/worktime/day.ts`: `workingDay()` — worked = union clipped to the day, first start, last end, blocks, breaks = span − worked; hints `break` (> 6 h with < 30 min, > 9 h with < 45 min of gaps ≥ 15 min), `continuous` (> 6 h without a gap ≥ 15 min), `openTimer`, `projectsOverPresence` (clock mode, `otherSec` > worked) (R6)
- [x] T009 [P] `src/lib/worktime/mode.ts`: `resolveMode(dayKey, rows)` with the order person's own mode → model's mode row → organisation row → `entries`, returning `{ mode, source, modelId }` (R4)
- [x] T010 [P] `src/lib/worktime/segments.ts`: `bookingSegments(timer, endAt)` (finished + running, ≥ 1 s; one segment when Σ ≠ `accumulatedMs`), `switchInstant(timer, now)` (whole seconds after the segment start), `shiftSegments(timer, newStart, now)` (moves the first segment; throws after the first pause) (R1, R2)
- [x] T011 [P] `src/lib/worktime/contract-defaults.ts`: `contractDefaults()` — model when assigned on the day and (no contract or assignment after the current row), else current contract, else organisation (R12)
- [x] T012 `src/lib/server/timer-booking.ts`: `bookTimer(tx, row, endAt)` inserts one entry per booking segment (project, activity, description, billable ?? project default; `date = new Date(startedAt)`), returns the entries; `timer.stop` in `src/lib/server/trpc/routers/timer.ts` uses it and returns `{ entry, entries, serverNow }`; `pause` appends `[segmentStartedAt, now]` to `segments`; `update` with `startedAt` uses `shiftSegments`; every `change()` sets `undo = null`
- [x] T013 `src/lib/server/worktime.ts`: `loadRecording(userId, orgId)` (organisation, model and person rows, ordered), `modeOn(dayKey)`, `entryIntervals(userId, orgId, fromMs, toMs)` (entries in projects of the organisation, starting from one day before the range), `runningTimerIntervals(userId, orgId, now)`
- [x] T014 Procedures in the `worktime` router of `src/lib/server/trpc/routers/attendance.ts`: `recording.*`, `models.*` (team organisations, `settings:manage`), `contractDefaults` per contracts/trpc.md; access through `mayManageContract`; publish `attendance` to affected people
- [x] T015 [P] Demo seed in `src/lib/server/db/seed.ts`: models "Entwicklung" (entries, 40 h, Mon–Fri, 30 days) and "Werkstatt" (clock, 38.5 h, Mon–Fri, 28 days); `u-kai`, `u-mira`, `u-lina` → Entwicklung, `u-finn` → Werkstatt from their first contract day
- [x] T016 Client of the new stop answer: `src/lib/stopwatch.svelte.ts` `stop()` returns `entries`; `handleStopAndSave` in `src/routes/+layout.svelte` opens the last entry and shows "N Einträge gebucht" when there are several (i18n `timer.bookedSeveral`)

**Checkpoint**: W1–W16 and the new API tests green; the app behaves as before except that a paused timer books one entry per segment.

---

## Phase 3: User Story 1 – Switch to the next task without a gap (P1) 🎯 MVP

**Goal**: picking another project while a timer runs books the current task up to that second and starts the next one at the same instant; undo for 10 s.

**Independent Test**: start on A, switch to B, stop B; end of A = start of B, sum = time from first start to stop (spec US1).

### Tests for User Story 1

- [x] T017 [P] [US1] Test `e2e/api.spec.ts`: `timer.switch` books A ending exactly where B starts; a paused A books its run time and B starts now; same project books nothing and applies the details; stale version 409; two parallel switches with one version → one 200, one 409, one booked entry; `timer.undoSwitch` restores project, start and pauses and deletes the entries, 409 after the entry was edited, after `timer.update`, after 120 s (set `undo.until` by SQL)
- [x] T018 [P] [US1] Test `e2e/working-time.spec.ts`: as kai, start on A, pick B in `stopwatch-project`, toast "Gewechselt zu …" with "Rückgängig"; entries touch; undo brings A back with its start
- [x] T019 [P] [US1] Test `e2e/timer-sync.spec.ts`: a switch on the desktop shows the new project on the phone without reload (FR-004)

### Implementation for User Story 1

- [x] T020 [US1] `timer.switch` in `src/lib/server/trpc/routers/timer.ts`: transaction, `SELECT … FOR UPDATE WHERE user_id AND version`, `switchInstant`, `bookTimer(tx, row, switchAt)`, update in place (new project, `running`, `startedAt = segmentStartedAt = switchAt`, `accumulatedMs = 0`, `segments = []`, `version + 1`, `undo` snapshot with `until = switchAt + 120 s`); same project → `update` path; publish `timer`; `checkBudget` (R1)
- [x] T021 [US1] `timer.undoSwitch` in the same file: lock by version with a live `undo`, compare every booked entry with the snapshot, delete them, write the previous timer back with `undo = null`; 409 "Rückgängig ist nicht mehr möglich." otherwise (R3)
- [x] T022 [US1] `src/lib/stopwatch.svelte.ts`: `switch(projectId, details)` and `undoSwitch()`; in `connectLive`, a `timer` snapshot with a different `startedAt` or none calls `refreshAll()` (R14)
- [x] T023 [US1] `src/lib/timer-actions.ts`: `switchTask(projectId, details?)` with the svelte-sonner toast, `UNDO_MS` = 10 s, action label `entryMenu.undo`, undo → `stopwatch.undoSwitch()` + `refreshAll()`
- [x] T024 [US1] Extract the header stopwatch from `src/routes/+layout.svelte` into `src/lib/components/clock/TaskTimer.svelte` (hooks `.sw`, `stopwatch-time`, `stopwatch-project`, `stopwatch-edit` unchanged, play button `timer-play`); while running or paused the picker's `onSelect` calls `switchTask` (running project: nothing); `src/lib/components/clock/HeaderClock.svelte` renders `TaskTimer` for now
- [x] T025 [US1] `TimerDialog` mode `'switch'` in `src/lib/components/TimerDialog.svelte` and `src/lib/appstate.svelte.ts` (project, activity, description, billable; submit "Wechseln"); picker footer `timer-switch-details` "Wechseln mit Details…" in `TaskTimer.svelte`
- [x] T026 [P] [US1] i18n `timer.switch.*` (toast, dialog, errors) in `src/lib/i18n/messages/de.ts` and `en.ts`

**Checkpoint**: US1 works on its own; switch race green against `make cluster`.

---

## Phase 4: User Story 2 – Start where the last entry ended (P1)

**Goal**: when idle, "ab HH:MM" next to the play button starts at the end of today's last entry.

**Independent Test**: book an entry ending 13:02, start with "ab 13:02"; the stopped entry starts 13:02 (spec US2).

### Tests for User Story 2

- [x] T027 [P] [US2] Test `e2e/working-time.spec.ts`: no "ab …" without an entry today; after booking one, `timer-play-last-end` shows its end and starts there to the millisecond (timer state via API); not offered for an entry of yesterday

### Implementation for User Story 2

- [x] T028 [US2] `lastBookingEnd(entries, userId, now, notBefore?)` in `src/lib/datetime.ts` (returns `max(end, notBefore)` when both exist today)
- [x] T029 [US2] `startFromLastEnd(projectId, end)` in `src/lib/timer-actions.ts`; button `timer-play-last-end` "ab HH:MM" next to `timer-play` in `src/lib/components/clock/TaskTimer.svelte`, from the layout's entries (FR-005, FR-006); i18n `timer.startFrom`

**Checkpoint**: US1 and US2 deployable together (plan step 2).

---

## Phase 5: User Story 3 – Working time from the booked entries (P1)

**Goal**: in the entries mode the attendance views count the entries; no second clock; ArbZG hints.

**Independent Test**: kai books 08:00–12:00 and 12:30–16:30 on an 8-hour day; `/attendance` shows 08:00, 16:30, 8:00, 0:30, ±0 and no clock (spec US3).

### Tests for User Story 3

- [x] T030 [P] [US3] Test `e2e/api.spec.ts`: `attendance.history` for kai (entries mode) with W1 through tRPC (begin, end, worked, break, saldo); overlapping entries count once; a leave day balances to 0 in the entries mode (FR-009); a running timer counts in `attendance.today`; `attendance.clockIn` → 409 "Die Arbeitszeit wird aus Zeiteinträgen erfasst."
- [x] T031 [P] [US3] Test `e2e/working-time.spec.ts`: kai's `/attendance` day card and row show the W1 values with the source note, no clock buttons; `day-summary` in the sidebar has `data-mode="entries"` and no buttons; a 12:10 restart shows `day-hint-break`
- [x] T032 [US3] Move the existing attendance tests in `e2e/api.spec.ts` to a person in the clock mode (log in as finn or `recording.setPerson` first) so they keep testing the Stempeluhr

### Implementation for User Story 3

- [x] T033 [US3] `buildAttendanceDay` in `src/lib/server/attendance.ts`: takes the day's mode, presence and entry intervals, calls `workingDay()`, sets `actualSec` from the mode and the new fields; target, credit, saldo as specs/010 D1
- [x] T034 [US3] `attendanceDays(user, from, to)` moves to `src/lib/server/worktime.ts` and loads records, entries, the running timer and mode rows; `attendance.history` / `calendarMonth` use it; new `attendance.today` in `src/lib/server/trpc/routers/attendance.ts`
- [x] T035 [US3] `attendance.clockIn` refuses in the entries mode (R10)
- [x] T036 [US3] `src/routes/+layout.server.ts`: today's mode, source and day through `worktime.ts`; `data.recording = { mode, source, modelName }`
- [x] T037 [US3] `src/lib/components/DaySummary.svelte` (worked, target, saldo, bar, mode label, link, no buttons, ticks while the counted source runs) via `attendance.today`; in `src/routes/+layout.svelte` it replaces `StempeluhrWidget` in the entries mode (the clock mode keeps the widget until US5); `src/lib/attendance.svelte.ts` reads today's day from `attendance.today`
- [x] T038 [US3] `src/routes/attendance/+page.svelte`: day card per mode (entries: worked, target, saldo, first start, last end, breaks, no clock buttons), rows with begin, end, break, hint chips (`day-hint-*`), the uncounted source muted "zählt nicht", the source note (`recording.source.*`)
- [x] T039 [P] [US3] i18n `worktime.day.*`, `recording.mode.*`, `recording.source.*`, `daySummary.*` in `src/lib/i18n/messages/de.ts` and `en.ts`

**Checkpoint**: the overtime account counts the entries; clock-mode people unchanged.

---

## Phase 6: User Story 5 – Stempeluhr for people who clock in and out (P2)

**Goal**: in the clock mode the Stempeluhr is the one clock, in the header; tasks run inside it and end at clock-out.

**Independent Test**: finn clocks in and out; day, saldo and account as before; the header shows the Stempeluhr, the sidebar no clock (spec US5).

### Tests for User Story 5

- [x] T040 [P] [US5] Test `e2e/api.spec.ts`: `attendance.clockOut` with a running task books it ending at the clock-out instant and returns the entries; a day with presence 7:00 and entries 7:30 has `projectsOverPresence`; records before a mode change keep counting on their days
- [x] T041 [P] [US5] Test `e2e/working-time.spec.ts`: as finn, `presence-clock` in the header, `day-summary` with `data-mode="clock"`, no `.sw` and no sidebar clock; clock in, `presence-task-start` → `presence-task` line; clock out → the task is booked

### Implementation for User Story 5

- [x] T042 [US5] `attendance.clockOut` in `src/lib/server/trpc/routers/attendance.ts`: same transaction closes the record and `bookTimer`s a running or paused task of the organisation at the clock-out instant; publishes `timer` and `attendance` (R9)
- [x] T043 [US5] `src/lib/components/clock/PresenceClock.svelte`: time present, `presence-clock-in` / `presence-clock-out`, `presence-menu` (business trip, `presence-task-start`, "Eintrag nachtragen"), yesterday's open-record dialog moved from `StempeluhrWidget.svelte`, the running task as `presence-task` line with stop and switch (reuses `TaskTimer` in a compact form)
- [x] T044 [US5] `HeaderClock.svelte` picks `PresenceClock` in the clock mode; `+layout.svelte` shows `DaySummary` in both modes; delete `src/lib/components/StempeluhrWidget.svelte`
- [x] T045 [US5] The gapless start inside `PresenceClock` passes today's latest clock-in as `notBefore` (spec edge case)
- [x] T046 [P] [US5] i18n `presence.*` in `src/lib/i18n/messages/de.ts` and `en.ts`

**Checkpoint**: one clock per person in both modes (SC-004); plan step 3 deployable.

---

## Phase 7: User Story 4 – Choose how each person records working time (P2)

**Goal**: admins set the default, models and per-person modes in the UI; models prefill contracts; admins see a member's days.

**Independent Test**: default "aus Zeiteinträgen", one member "Stempeluhr"; each sees their clock and counts accordingly (spec US4).

### Tests for User Story 4

- [x] T047 [P] [US4] Test `e2e/api.spec.ts`: `attendance.history({ userId })` 200 for an orgadmin, 403 for a member, 403 for a non-member ID
- [x] T048 [P] [US4] Test `e2e/working-time.spec.ts`: as nora, create a model in `/settings/worktime`, assign mira from today in `/settings/users` (`recording-member` → `recording-dialog`); mira's header shows the Stempeluhr after reload; a new contract row for a Werkstatt person is prefilled 38.5 h / Mon–Fri / 28; `/attendance?user=` shows kai's days read-only

### Implementation for User Story 4

- [x] T049 [US4] `attendance.history` / `calendarMonth` take `userId` (`attendance:read:all` + membership) in `src/lib/server/trpc/routers/attendance.ts` (R13)
- [x] T050 [P] [US4] `src/lib/components/worktime/RecordingSettingsCard.svelte` and `WorkModelDialog.svelte` on `src/routes/settings/worktime/+page.svelte`: default timeline, model list (mode today, hours, days, leave days, people), create/edit/delete, mode timeline; dates with `DateInput`
- [x] T051 [P] [US4] `src/lib/components/worktime/RecordingDialog.svelte` and column "Erfassung" in `src/routes/settings/users/+page.svelte`: rows from date, model, own mode, "Vertragszeile mit den Werten des Modells anlegen" (`createContract`)
- [x] T052 [P] [US4] Personal organisations: the owner's mode in `RecordingSettingsCard` (`personal`) on `src/routes/settings/worktime/+page.svelte` (built instead of a profile card)
- [x] T053 [US4] Contract prefill from `worktime.contractDefaults` in `src/lib/components/WorkContractsPanel.svelte` and the contract dialog of `src/routes/settings/users/+page.svelte` (FR-018)
- [x] T054 [US4] `/attendance?user=` member picker `attendance-member` for admins of team organisations, read-only days, in `src/routes/attendance/+page.svelte`
- [x] T055 [P] [US4] i18n `recording.*`, `models.*` in `src/lib/i18n/messages/de.ts` and `en.ts`

**Checkpoint**: all stories work; plan step 4 deployable.

---

## Phase 8: Polish & Cross-Cutting Concerns

- [x] T056 [P] `CLAUDE.md`: key files (`src/lib/worktime/`, `src/lib/server/worktime.ts`, `timer-booking.ts`, `components/clock/`), e2e list (`worktime-rules.spec.ts`, `working-time.spec.ts`), conventions (a booking writes one entry per run segment; the mode of a day comes from `resolveMode`; one clock per person)
- [x] T057 [P] `specs/README.md` row and the spec's status; what building taught back into spec and plan
- [x] T058 `npm run check`, `npm run lint`, migration drift check; full e2e suite locally against a fresh database; `api.spec.ts -g switch` against `make cluster`
- [x] T059 Manual checks 1–6 of quickstart.md in the browser, desktop and phone width

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (1)** → **Foundational (2)** → every story.
- **US1 (3)** needs Foundation (T010, T012).
- **US2 (4)** needs `TaskTimer` from US1 (T024).
- **US3 (5)** needs Foundation (T008, T009, T013); `DaySummary` sits next to `HeaderClock` from T024.
- **US5 (6)** needs US3 (T034, T036, T037) and `TaskTimer` (T024).
- **US4 (7)** needs the API of T014 and, for the admin view, T034.
- **Polish (8)** after the stories that ship.

### User Story Dependencies

```text
Setup → Foundation ─┬─ US1 ── US2
                    ├─ US3 ── US5
                    └────────────── US4 (UI; admin view after US3)
```

US1/US2 and US3 can be built in parallel after the Foundation; they meet in
`+layout.svelte` (T024 vs T037: one person edits the layout at a time).

### Within Each Story

Tests first and failing → server → client state → components → i18n.

### Parallel Opportunities

- Phase 1: T003 next to T001/T002.
- Phase 2: T005, T006 (tests in one file: write them in one sitting), T007,
  T009, T010, T011, T015 in parallel; T008 after T007; T012 after T010; T014
  after T009, T011, T013.
- Each story: its test tasks marked `[P]` together; i18n tasks `[P]`.
- US4: T050, T051, T052 are separate components.

## Parallel Example: User Story 1

```text
T017 api tests for switch/undo   ┐
T018 browser test for the switch ├─ together
T019 timer-sync test             ┘
T020 → T021 (same router file), then T022 → T023 → T024 → T025; T026 any time
```

## Implementation Strategy

### MVP first

Setup, Foundation, US1: gapless switching is the core of the request and
works without the modes. Validate with quickstart check 1, deploy.

### Incremental delivery

1. Setup + Foundation (plan step 1) → deploy, nothing visible but segment
   booking.
2. US1 + US2 (step 2) → deploy.
3. US3 + US5 (step 3) → deploy; the overtime account starts counting.
4. US4 (step 4) → deploy; steps 3 and 4 may ship together.

## Notes

- Never edit repo files while a local e2e run is going (memory note on the
  local e2e server).
- Prettier only on changed files (CRLF checkout).
- Commit per phase or per story, Conventional Commits.
