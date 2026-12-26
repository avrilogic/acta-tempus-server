# Research: Working time and task timer as one flow

Decisions behind [plan.md](plan.md). Each one names what was chosen, why, and
what was set aside. Code references are to the state of `main` at `2ff1b06`.

## R1 — A switch is one transaction on the timer row

**Decision**: New procedure `timer.switch`. In one transaction it locks the
user's `active_timers` row with `SELECT … FOR UPDATE WHERE version = $v`,
books the running timer as entries ending at the switch instant (R2), and
updates the same row in place to the new project with `state = running`,
`startedAt = segmentStartedAt = switchAt`, `accumulatedMs = 0`,
`segments = []`, `version + 1`. A stale version finds no row → 409, the same
message as `change()` today.

**Rationale**: FR-002 asks for "both or neither, also when several devices
act at the same moment". Two parallel switches both wait on the row lock; the
second re-checks `version = $v` after the first commits (PostgreSQL re-evaluates
the condition on the locked row), finds nothing and gets 409, so the time is
never booked twice (US1 scenario 5, SC-001). Updating in place keeps the
primary key (`user_id`) and avoids the window between a delete and an insert
in which `timer.start` from a third device could slip in.

**The instant**: `switchAt = segmentStart + round((now − segmentStart) / 1000) × 1000`
for a running timer, `now` rounded to the second for a paused one. The booked
entry's `durationSec` is whole seconds, so the next timer starting at exactly
`startedAt + durationSec × 1000` makes the two entries touch to the
millisecond (FR-002, SC-001). The new timer may start up to half a second
ahead of the server clock; `checkStart` already allows 60 s of skew.

**Same project**: a switch to the project that runs books nothing; the
request is applied like `timer.update` (activity, description, billable).

**Alternatives considered**: `stop` then `start` from the client (two calls,
a failure in between leaves a gap or a lost start); delete and insert inside
one transaction (correct, but needs `onConflictDoNothing` games for a parallel
`start`).

## R2 — The timer remembers its run segments; booking writes one entry per segment

**Decision**: `active_timers.segments jsonb not null default '[]'` holds the
finished run segments as `[startMs, endMs]` pairs. `pause` appends
`[segmentStartedAt, now]`. Booking (stop, switch, clock-out) writes one entry
per segment, the running one included, all with the timer's project,
activity, description and billable; segments shorter than one second are
dropped. `accumulatedMs` stays and is still maintained (the previous release
reads it).

**Rationale**: An entry is a start and a duration (`time_entries.started_at`,
`duration_sec`). A paused timer booked as one entry squeezes its pauses out:
09:00–17:00 with a 30-minute lunch pause becomes "09:00, 7:30", which ends at
16:30 in the calendar and in the working day. The day would then show the
last end 16:30 and no break, and the break hint of FR-010 would fire on a day
with a proper break. One entry per segment records what happened, so the
calendar, the working day and the hint agree (spec edge case "Pauses of the
running timer are breaks"). Toggl and Clockify go further and have no pause
at all ("continue" creates a new entry); keeping the pause button with a
continuous display while the data is split keeps today's interaction.

**Rolling update**: a pod of the previous release pauses without appending.
When `Σ segments ≠ accumulatedMs` at booking time, the booking falls back to
today's single entry (`startedAt`, `accumulatedMs + running`). The API test
that sets `accumulated_ms` by SQL exercises exactly this path.

**Moving the start of a timer with segments** (`timer.update` with
`startedAt`, specs/008 US2): the new start replaces the start of the first
segment (the running one when there is none), and `accumulatedMs` changes by
the same amount, so "the recorded time changes by exactly the shift" still
holds. A new start after the end of the first finished segment is refused
("Die Startzeit liegt nach der ersten Pause."); before, such a shift took the
time out of the running segment, which no longer has a place in a segment
list. Moving the start earlier, the common case (a forgotten start), works as
before.

**Stop response**: `{ entry, entries, serverNow }`. `entries` lists every
booked entry; `entry` is the last one, the one the dialog after stopping
opens. With no pause both are the same, so the previous client keeps working.

**Alternatives considered**: an `ended_at` or `paused_sec` column on entries
(every editor of entries would have to keep it consistent, and the calendar
would still draw the squeezed block); pause books the segment at once and
resume starts a new timer (the display would restart at 0:00 after every
pause).

## R3 — Undo of a switch is a server-side snapshot

**Decision**: The switch stores `active_timers.undo jsonb` on the new row:
the previous timer's fields (project, activity, description, billable, state,
`startedAt`, `segmentStartedAt`, `accumulatedMs`, `segments`), the booked
entries as written (id, project, activity, start, duration, description,
billable), and `until = switchAt + 120 s`. `timer.undoSwitch({ version })`
locks the row with that version and a non-null `undo` that has not expired,
checks that every booked entry still exists unchanged, deletes them, and
writes the previous timer back (`version + 1`, `undo = null`). Any other
change of the timer (`change()`, `update`, `pause`, `resume`, a second switch)
sets `undo = null`.

**Rationale**: FR-003 restores the previous timer exactly and removes the
booked entry only if it was not changed. The server holds the truth: a client
that sends the old state back could restore a start further back than the
24 hours of `checkStart`, and a second device could not undo at all. The
client shows the toast for 10 s (`UNDO_MS` of `entry-actions.ts`); the server
allows 120 s so a slow click still works. Restoring the previous running
timer counts the time since the switch to it, which is what "as if the switch
had not happened" means.

**Alternatives considered**: the client replays `entries.delete` and
`timer.start(startedAt)` (two steps, loses pauses, races with other devices);
a separate `timer_switches` table (more schema for a two-minute lifetime).

## R4 — Recording mode: organisation and model timelines, person rows

**Decision**: Three tables (details in [data-model.md](data-model.md)):

- `work_models`: a named model of a team organisation with contract defaults.
- `recording_modes`: timelines of the mode, one per organisation default
  (`model_id` null) and one per model, each row "from this day on: entries |
  clock".
- `work_assignments`: per person and organisation, rows "from this day on:
  model M or none, own mode or none".

The mode of a person on a day is resolved by a pure function
(`src/lib/worktime/mode.ts`):

1. the person's latest assignment row on or before the day: its own mode if
   set;
2. else, if that row names a model, the model's latest mode row on or before
   the day;
3. else the organisation's latest mode row on or before the day;
4. else `entries`.

The result carries the source (`person`, `model`, `organisation`, `default`)
and the model's name, so the attendance page can say why a day counts as it
does (SC-006).

**Rationale**: FR-012 and FR-015 need a mode that changes over time without
changing past days, at three levels with a fixed precedence. Keeping the
model's mode as its own timeline means changing "Fertigung" from the
Stempeluhr to entries "from 1 March" leaves February as it was, without
copying rows into every assigned person. Rows are few (a handful per
organisation), so resolving per day in memory is cheap.

**Alternatives considered**: one overloaded table for all three kinds
(three meanings per row, harder to constrain); copying a model's mode change
into person rows (a later person row would silently override the model
again); a mode column on `work_time_contracts` (ties two independent
decisions to one row, and a person without a contract would have no mode).

## R5 — Rollout: the organisation timelines start with the Stempeluhr

**Decision** (spec Q3 A): migration `0007` inserts two `recording_modes`
rows for every existing organisation: `clock` from 1970-01-01 and `entries`
from the moment the migration runs (`now()`). An organisation created later
has no rows and resolves to `entries` (step 4 of R4). Assignments are not
created. An admin (the owner of a personal organisation) can add an
`entries` row with an earlier date, for the organisation or for one person,
to recount past days from entries.

**Rationale**: Days before the rollout keep counting from the attendance
records, so every existing saldo stays as it is (FR-016, SC-005). The
migration writes `now()` rather than a midnight because `day` columns are
compared by their date key in the server's `TZ` (`dateKey()`), and the
database session's time zone may differ from the app's: `date_trunc('day',
now())` in UTC would be yesterday in Berlin between midnight and 01:00/02:00.
Hardly anybody uses the system yet, so no per-person analysis of
recent records is needed (Q3 B set aside).

## R6 — The working day is one pure function for both modes

**Decision**: `src/lib/worktime/day.ts` (relative imports only, like
`src/lib/leave/`) computes a working day from intervals:

- input: the day's start and end instants (local midnight to next midnight,
  computed on the server), the intervals of the counted source, and the other
  source's total for the cross-check;
- worked = length of the union of the intervals clipped to the day (overlaps
  once, FR-007; an entry over midnight counts on each day for its part);
- first start, last end, `blocks` (the merged intervals), breaks = span minus
  worked (FR-008);
- hints (FR-010, FR-020): `break` when worked > 6 h and the breaks that count
  are < 30 min, or worked > 9 h and < 45 min; `continuous` when a stretch of
  more than 6 h has no counting break; `openTimer` when the running timer
  started on an earlier day; `projectsOverPresence` in the clock mode when the
  union of project entries exceeds presence.

Only gaps of at least 15 minutes count as breaks for the hint: ArbZG § 4
lets the break be split into parts "von jeweils mindestens 15 Minuten", and
forbids more than six hours in a row without one. The day still shows every
gap as break time; the 15 minutes only decide the hint. The app never inserts
or deducts breaks (spec assumption).

The entries mode feeds the person's entries in projects of the organisation
(`time_entries` joined with `projects.org_id`) as `[startedAt, startedAt +
durationSec × 1000)`, plus the running timer's segments up to now for today.
The clock mode feeds the attendance records as today
(`clockedOut !== null && !unresolved`). `buildAttendanceDay` keeps the target,
credit and saldo of specs/010 D1 unchanged and takes `actualSec` from the
mode of the day (FR-009).

**Rationale**: One function for both modes keeps the day, the week, the
month and the hints consistent and testable without a browser (as
`e2e/leave-rules.spec.ts` does for leave). The cross-check needs both sources
anyway, so loading both costs one query.

**Not in this feature**: the 10-hour maximum of ArbZG § 3 and the 11-hour rest
of § 5 (same function, later).

## R7 — One clock in the header, the day's balance in the sidebar

**Decision**: The header shows the person's one clock for the mode of today
(FR-014): the task timer in the entries mode, the Stempeluhr (time present,
clock in/out, business trip) in the clock mode. In the clock mode a running
task timer shows inside the Stempeluhr control as a second line "Projekt ·
0:42" with stop and switch; the task timer starts from the control's menu
(FR-019). The sidebar widget under "Zeiterfassung" becomes a day summary in
both modes: worked today, target, saldo, a label "aus Zeiteinträgen" or
"Stempeluhr", a link to `/attendance`, and no buttons.

**Rationale**: The two clocks are easy to confuse because both had buttons and both
ticked in different places. One control with buttons in one place, and a
balance without buttons elsewhere, answers "which clock do I use" and "why
does my account show this" from the screen (SC-004, SC-006). The day summary
replaces the widget's progress bar, which people of both modes find useful.
The dialog for yesterday's forgotten clock-out moves into the Stempeluhr
control.

**Alternatives considered**: the Stempeluhr stays in the sidebar for the clock
mode (US5 scenario 1 puts it in the header; two places for "the clock" is the
confusion this feature removes); no sidebar summary in the entries mode (the
person would have to open `/attendance` to see the day's target).

## R8 — Switching and the gapless start in the header

**Decision**: While a timer runs or is paused, picking another project in the
header's project picker switches (R1) and shows a toast "Gewechselt zu B — A
gebucht (1:30)" with "Rückgängig" for 10 s. Correcting the project of the
running timer, which the picker did until now, stays in the timer dialog
(edit mode has a project field). A third mode of `TimerDialog`, `switch`,
offers project, activity, description and billable for the next task (US1
scenario 3), reachable from the picker's footer "Wechseln mit Details…".

When idle, the start button gets a second button "ab 13:02" next to it when
`lastBookingEnd()` (already in `src/lib/datetime.ts`) finds an end today in
the past (FR-005). It starts with `startedAt` equal to that end to the
millisecond (FR-006). In the clock mode the offer is the later of that end
and today's latest clock-in (spec edge case).

**Rationale**: Picking a project while a timer runs is where people expect a
switch; re-labelling the running time is the rarer case and keeps its
explicit place. The undo toast covers a slip. Two clicks at most from any
page for the gapless start (SC-002): choose the project, click "ab 13:02";
one if the project is already chosen.

## R9 — Clocking out ends a running task in the same step

**Decision**: `attendance.clockOut` books a running or paused task timer of
the same organisation ending at the clock-out instant (R2 booking) in the
same transaction that closes the record (FR-021), and publishes `timer` and
`attendance`.

**Rationale**: Follows from Q2: project time after presence would only raise
the hint of FR-020. The booking helper of R1/R2 is shared, so stop, switch and
clock-out book alike.

## R10 — The server enforces the mode

**Decision**: `attendance.clockIn` refuses with 409 "Die Arbeitszeit wird aus
Zeiteinträgen erfasst." when today's mode is `entries`. Corrections of
existing records stay possible in both modes (records of days before a mode
change).

**Rationale**: Constitution II: what the UI hides, the server refuses. A
stray record in the entries mode would not count, but would trigger the
open-attendance reminder.

## R11 — Who sets modes and models

**Decision**: Modes of people and the organisation default: in team
organisations `attendance:manage:all` (orgadmins), in a personal organisation
its owner for themselves — the same rule as contracts (specs/010 D9,
`mayManageContract`). Models: `settings:manage` in team organisations only (a
personal organisation has one person; its owner sets the mode directly).
Every procedure scopes IDs to `ctx.user.orgId`; a target user must be a member
(`getMembership`). A member reads their own mode and its source.

## R12 — Contract defaults from the model

**Decision**: `worktime.contractDefaults({ userId, validFrom })` returns the
values a new contract row is prefilled with: the model's defaults when the
person is assigned to a model on that day and either has no contract yet or
the assignment started after their current contract row; otherwise the
current contract row; otherwise the organisation's defaults
(`weeklyHoursTarget`, `workDays`, `defaultLeaveDays`). Both contract dialogs
(profile, `settings/users`) use it. The assignment dialog offers "Vertragszeile
mit den Werten des Modells anlegen" (on by default when the person has no
contract). Changing a model never touches existing contracts (FR-018).

**Rationale**: Q1 A. A part-time worker in "Fertigung" keeps their own hours
on their next contract row; a person newly assigned to the model gets the
model's values. One server function keeps the two dialogs in step.

## R13 — Admins see a member's working days

**Decision**: `attendance.history` and `attendance.calendarMonth` take an
optional `userId`; another person's days need `attendance:read:all` and
membership in the active organisation. `/attendance?user=<id>` shows them
read-only with a member picker for admins of team organisations (FR-017).

**Rationale**: Today no page shows admins another member's attendance; FR-017
needs one place. The attendance page already renders days; a parameter is the
smallest change.

## R14 — Live updates

**Decision**: Switch and undo publish `timer`; clock-out with a running task
publishes `timer` and `attendance`; a mode change publishes `attendance` to
the person (their layout reloads and the header changes clocks). On the
client, a `timer` snapshot whose `startedAt` differs from the previous one, or
that ends the timer, also calls `refreshAll()`: entries were booked, so the
day summary and the attendance page reload (FR-004).

## R15 — Tests without a new runner

**Decision**: `e2e/worktime-rules.spec.ts` imports only
`src/lib/worktime/*.ts` and runs without a browser (W1–W16 in
[quickstart.md](quickstart.md)): union and clipping, breaks and the ArbZG
hints, mode resolution, segment booking and shifting, contract defaults.
`e2e/api.spec.ts` covers every new and changed procedure, including two
parallel switches. `e2e/working-time.spec.ts` drives the browser. The race
test also runs against `make cluster` (constitution V: locks).
