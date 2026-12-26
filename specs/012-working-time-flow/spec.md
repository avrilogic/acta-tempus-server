# Feature Specification: Working time and task timer as one flow

**Feature Branch**: `012-working-time-flow` (work happens on `main`; the name labels the folder)

**Created**: 2026-12-06

**Status**: Built 2026-12-06 ([plan.md](plan.md), [tasks.md](tasks.md))

**Input**: There are two stopwatches that work differently, one for working time
and one for tasks, and that is confusing. Better is a clock that switches from
one task to the next without a break, with the end of the last task as the start
time. Both ways of recording stay on offer, chosen per organisation or person: a
Stempeluhr where it is clear what people do, for example in production, and
time entries for people who book projects on customers.

## Context

What exists today:

- **Task timer** (header): one per person, kept on the server and shown on
  every device. Start, also in the past (up to 24 h, `specs/008`), pause,
  resume, edit while running, stop. Stopping books a time entry (start and
  duration) and opens it. A second start while one runs is refused ("Es läuft
  bereits ein Timer"), so changing the task means: stop, look at the entry,
  start again, which leaves a gap. "Seit letztem Eintrag (11:01)" exists only
  inside the dialog "Mit Startzeit starten", not at the play button.
- **Stempeluhr** (sidebar widget and `/attendance`): clock in and out, several
  sessions per day, business trips, a forgotten clock-out is resolved the next
  day, records can be corrected. The day's target comes from the work
  contract; absences, holidays, leave and closures count through the day cost
  of `specs/010`; saldo per day and an overtime account.
- **The two do not know each other.** Someone who uses only the task timer
  has an empty overtime account; someone who uses both records the same
  hours twice.
- **Work contracts** are a timeline per person and organisation: valid from,
  weekly hours, work days, leave days (`specs/010`); in team organisations
  only admins change them.
- **Roles** today are permission roles only: `orgadmin`, `member`, `solo`
  per organisation, plus the platform superadmin (`docu/feat/multi-role`).
  There is no way to group people by how they work.
- Reminders exist for long-running timers, open attendance and missing time.

## User Scenarios & Testing _(mandatory)_

### User Story 1 - Switch to the next task without a gap (Priority: P1)

A software engineer works on project A with the timer running. A customer
calls about project B. She picks project B at the timer in the header; the
entry for A ends at that second and B runs from the same second. Nothing opens
in between. If she picked the wrong project, she undoes the switch from the
message that appears, or corrects the booked entry later.

**Why this priority**: It is the core of the request: transitions without
gaps, the way people actually work, in one action instead of three.

**Independent Test**: Start a timer on A, switch to B, stop B; the two entries
touch exactly (end of A = start of B) and their sum equals the time from the
first start to the stop.

**Acceptance Scenarios**:

1. **Given** a timer runs on A since 09:00, **When** the person switches to
   B at 10:30:15, **Then** an entry for A from 09:00 to 10:30:15 is booked
   and the timer runs on B since 10:30:15, on every device of the person.
2. **Given** the switch just happened, **When** the person chooses "Rückgängig"
   in the message, **Then** the booked entry is gone and the timer runs on A
   again as if the switch had not happened.
3. **Given** a timer runs on A, **When** the person switches and chooses an
   activity and a description for B, **Then** B starts with them, and A is
   booked with the activity and description it had.
4. **Given** the timer on A is paused, **When** the person switches to B,
   **Then** A is booked with the time it ran and B starts now.
5. **Given** the timer on A was changed on another device a moment ago,
   **When** the person switches on this device, **Then** the switch is refused
   with a message and nothing is booked twice.

---

### User Story 2 - Start where the last entry ended (Priority: P1)

After lunch, or after booking a call by hand, a person starts the timer and
wants it to begin where the last entry of today ended, not now. The start
offers "ab 13:02" next to "jetzt", one click each.

**Why this priority**: Gapless days need gapless starts too; today this takes
the dialog and three clicks.

**Independent Test**: Book an entry ending 13:02, start the timer with "ab
13:02"; the timer shows the time since 13:02 and the stopped entry starts
13:02.

**Acceptance Scenarios**:

1. **Given** the last entry of today ended 13:02 and nothing runs, **When**
   the person opens the start, **Then** "ab 13:02" is offered next to "jetzt"
   and either one starts the timer with one click.
2. **Given** the last entry ended yesterday or nothing was booked today,
   **When** the person opens the start, **Then** only "jetzt" (and the
   existing dialog for another start time) is offered.
3. **Given** the last entry ended more than 24 hours ago or in the future,
   **When** the start is shown, **Then** "ab …" is not offered.

---

### User Story 3 - Working time from the booked entries (Priority: P1)

A person whose working time is recorded from entries uses only the task timer.
The attendance page shows each day from the entries: first start, last end,
time worked, breaks (the gaps between entries), the day's target and saldo,
and the overtime account. There is no second clock.

**Why this priority**: It removes the confusion that started this feature and
gives such people an overtime account without recording twice.

**Independent Test**: For a person in this mode, book 08:00–12:00 and
12:30–16:30 on a day with an 8-hour target; the attendance page shows begin
08:00, end 16:30, worked 8:00, break 0:30, saldo 0:00, and no clock in the
sidebar.

**Acceptance Scenarios**:

1. **Given** a person in the mode "aus Zeiteinträgen", **When** they open any
   page, **Then** only the task timer is shown; the Stempeluhr widget is not.
2. **Given** entries 08:00–12:00 and 12:30–16:30 and a target of 8 hours,
   **When** the day is shown, **Then** worked 8:00, break 0:30, saldo ±0.
3. **Given** two entries overlap (10:00–11:00 and 10:30–11:30), **When** the
   day is counted, **Then** the overlap counts once (worked 1:30).
4. **Given** the timer runs, **When** the attendance page is open, **Then**
   today's worked time grows with it.
5. **Given** a day with leave, a holiday or a closure (`specs/010`), **When**
   it is counted, **Then** the target and credit follow the day cost exactly
   as for the Stempeluhr.
6. **Given** more than six hours without a break of at least 30 minutes on a
   day, **When** the day is shown, **Then** a hint names the missing break
   (ArbZG § 4); nothing is changed automatically.

---

### User Story 4 - Choose how each person records working time (Priority: P2)

An admin of a team organisation sets how working time is recorded: the
organisation's default and, per person, "aus Zeiteinträgen" or "Stempeluhr".
Production staff clock in and out; developers book projects. A personal
account chooses for itself.

**Why this priority**: Without it every organisation gets one mode for all;
with it both kinds of work fit one organisation.

**Independent Test**: In a team organisation set the default to "aus
Zeiteinträgen" and one member to "Stempeluhr"; that member sees the Stempeluhr,
another member sees only the task timer, and each one's attendance page counts
accordingly.

**Acceptance Scenarios**:

1. **Given** an admin, **When** they change the organisation's default,
   **Then** every person without their own choice follows it from the date
   given.
2. **Given** an admin, **When** they set a person's mode from a date,
   **Then** days before keep their previous mode and data, days from then
   count in the new mode.
3. **Given** a member of a team organisation, **When** they try to change
   their mode, **Then** they cannot (same rule as contracts, `specs/010` D9).
4. **Given** a personal organisation, **When** its owner changes the mode,
   **Then** it applies to them from the date given.
5. **Given** an admin, **When** they create a work-time model "Fertigung"
   with the Stempeluhr and assign people to it from a date, **Then** those
   people record with the Stempeluhr from that date, unless a person has a mode
   of their own.
6. **Given** a model "Fertigung" with 38.5 weekly hours, Monday to Friday and
   28 leave days, **When** an admin adds a contract row for a person of that
   model, **Then** the row is prefilled with these values and the admin can
   change them before saving.
7. **Given** existing contracts of people in a model, **When** the admin
   changes the model's contract defaults, **Then** the existing contracts stay
   as they are.

---

### User Story 5 - Stempeluhr for people who clock in and out (Priority: P2)

A production worker clocks in at the start of the shift and out at the end;
the Stempeluhr works as today, and it is the one clock they see. Someone in
this mode who also books projects can still do so, by hand or with the task
timer from the clock's menu; that project time does not count toward working
time, which comes from the Stempeluhr alone.

**Why this priority**: The Stempeluhr exists and is used; it must keep
working, now as a deliberate choice rather than a second clock for everyone.

**Independent Test**: A person in the Stempeluhr mode clocks in and out; their
day, saldo and overtime account are the same as before this feature.

**Acceptance Scenarios**:

1. **Given** a person in the Stempeluhr mode, **When** they look at the
   header, **Then** they see the Stempeluhr there (clock in, out, time today)
   and not a second clock in the sidebar.
2. **Given** existing attendance records, **When** this feature is deployed,
   **Then** every record, saldo and overtime account is unchanged.
3. **Given** a person in the Stempeluhr mode is clocked in, **When** they
   start the task timer on a project from the clock's menu, **Then** the task
   shows inside the same clock as a labelled second line, and the day's worked
   time still comes from clocking in and out only.
4. **Given** a day with 7:00 of presence and 7:30 of booked project time,
   **When** the day is shown, **Then** a hint says that project time exceeds
   presence; nothing is changed.
5. **Given** the task timer runs, **When** the person clocks out, **Then** the
   task is booked ending at the clock-out instant.

---

### Edge Cases

- A switch at the same moment on two devices: one wins, the other gets a
  conflict; never two booked entries for the same time.
- Switching to the project that already runs: nothing is booked; the timer's
  details may change as an edit.
- A timer forgotten overnight in the entries mode: the long-timer reminder
  stays; the day's working time is shown with the open entry marked until it
  is corrected.
- An entry that crosses midnight counts on each calendar day for the part
  that lies in it.
- Pauses of the running timer are breaks in the entries mode: the day shows
  them as breaks, not as worked time.
- A person changes mode in the middle of a week: the week's total adds days of
  both modes; each day counts in the mode valid on that day.
- Entries of other organisations of the same person do not count toward this
  organisation's working time.
- A day with entries and with attendance records in the entries mode (records
  from before the change on the same day): the mode valid on that day decides;
  the other data stays visible but does not count.
- Undo after the booked entry was already edited or moved: undo is no longer
  offered; the entry stays as edited.
- A person not employed on a day (no contract, 0 hours): entries count as
  worked time but there is no target, as today.
- In the Stempeluhr mode the gapless start offers the later of the last
  entry's end and today's latest clock-in, so a task after the lunch break
  does not start inside the break.

## Requirements _(mandatory)_

### Functional Requirements

**Switching (US1)**

- **FR-001**: While a timer runs or is paused, the person MUST be able to
  pick another project (and optionally activity, description, billable) at the
  timer and switch in one action.
- **FR-002**: A switch MUST book the current timer as an entry ending at the
  switch instant and start the new timer at the same instant, as one step: both
  happen or neither does, also when several devices act at the same moment.
- **FR-003**: After a switch the person MUST see a message with "Rückgängig"
  for at least 10 seconds; undo restores the previous timer exactly (project,
  activity, description, billable, start, paused time) and removes the booked
  entry, as long as that entry was not changed meanwhile.
- **FR-004**: All devices of the person MUST show the switched timer without
  reloading.

**Gapless start (US2)**

- **FR-005**: When nothing runs and the person's last entry ended today, in the
  past and less than 24 hours ago, starting MUST offer "ab HH:MM" (that end)
  next to "jetzt", each as one click.
- **FR-006**: A start "ab HH:MM" MUST NOT create an overlap with the last
  entry; the start equals its end to the second.

**Working time from entries (US3)**

- **FR-007**: For a day in the mode "aus Zeiteinträgen", worked time MUST be
  the union of the person's entries of that organisation lying in that
  calendar day (overlaps once), plus the running timer for today.
- **FR-008**: The day MUST show first start, last end, worked time, breaks
  (time between first start and last end that is not worked), target, credit
  and saldo; weeks and months add days up; the overtime account adds saldos as
  today.
- **FR-009**: Target and credit MUST follow the day cost of `specs/010`
  (contract work days, holidays, half days, closures, leave, sickness)
  regardless of mode.
- **FR-010**: Days with more than six hours worked and less than 30 minutes of
  breaks (more than nine hours and less than 45 minutes) MUST show a hint;
  the data is not changed.
- **FR-011**: In the entries mode the Stempeluhr widget and clock-in MUST NOT
  be shown; absences (sick, other) and leave are still entered as today.

**Recording mode (US4, US5)**

- **FR-012**: Each organisation MUST have a default recording mode; each
  person MAY have their own, valid from a date, so a person's mode can change
  over time without changing past days.
- **FR-013**: In team organisations only admins (who keep contracts) MUST be
  able to set modes; in a personal organisation the owner sets their own.
- **FR-014**: Each person MUST see exactly one clock: the task timer in the
  entries mode, the Stempeluhr in the Stempeluhr mode. A task timer running for
  a person in the Stempeluhr mode shows inside that one clock as a labelled
  second line, never as a clock of its own.
- **FR-015**: An organisation MUST be able to define named work-time models,
  each with a recording mode and contract defaults (weekly hours, work days,
  leave days), and assign people to them from a date. The mode of a day is the
  person's own mode if they have one for that day, else their model's, else
  the organisation's default.
- **FR-016**: At rollout the organisation default MUST become "aus
  Zeiteinträgen" from the rollout day; days before it count as before, from
  the Stempeluhr, so every existing attendance record, saldo and overtime
  account stays as it is. An admin (the owner in a personal organisation) MAY
  set a mode from an earlier date to recount past days from entries.
- **FR-017**: Admins MUST see each member's working days (both modes) where
  they see attendance today, with the mode the day was counted in.
- **FR-018**: When a contract row is created for a person assigned to a
  model, weekly hours, work days and leave days MUST be prefilled from the
  model and stay editable; changing a model's defaults MUST NOT change existing
  contracts.

**Projects in the Stempeluhr mode (US5)**

- **FR-019**: A person in the Stempeluhr mode MUST still be able to book
  project entries by hand and to use the task timer (start, switch, gapless
  start) from the clock's menu; these entries MUST NOT count toward working
  time.
- **FR-020**: On a day where a person's project entries exceed their presence,
  the day MUST show a hint; the data is not changed.
- **FR-021**: Clocking out while the task timer runs MUST book the task ending
  at the clock-out instant, in the same step.

### Key Entities

- **Recording mode**: how a person's working time is recorded on a day —
  "aus Zeiteinträgen" or "Stempeluhr"; has a valid-from date per person, the
  organisation's default otherwise.
- **Work-time model**: a named group of the organisation ("Fertigung",
  "Entwicklung") with a recording mode and contract defaults (weekly hours,
  work days, leave days); people are assigned to it from a date. The defaults
  only prefill new contract rows. Not a permission role.
- **Switch**: the pair of a booked entry and the timer started at its end;
  can be undone shortly after.
- **Working day**: per person, organisation and calendar day — first start,
  last end, worked, breaks, target, credit, saldo, the mode it was counted in,
  and hints (missing break, open timer).

## Success Criteria _(mandatory)_

### Measurable Outcomes

- **SC-001**: Changing the task takes one action and leaves 0 seconds between
  the two entries, measured over 100 switches including two-device races.
- **SC-002**: Starting from the end of the last entry takes at most two clicks
  from any page.
- **SC-003**: A person in the entries mode who books a full week only with the
  timer sees a correct overtime account for that week without any other input.
- **SC-004**: No person sees two clocks at the same time; in the Stempeluhr
  mode a running task appears only inside the one clock.
- **SC-005**: After the rollout, every existing attendance day shows the same
  worked time and saldo as before.
- **SC-006**: A person can explain from the screen alone which clock they use and
  why their overtime account shows what it shows.

## Clarifications

### Session 2026-12-06

- Q1: What does a work-time model carry? → A: Recording mode plus contract
  defaults (weekly hours, work days, leave days). The defaults prefill a new
  contract row; a person's own values override, and existing contracts do not
  change with the model (US4, FR-015, FR-018). Not chosen: mode only; no
  models.
- Q2: Do people in the Stempeluhr mode book projects? → A: Yes. The
  Stempeluhr is their one clock; project entries are booked by hand or with
  the task timer from the clock's menu, do not count toward working time, and
  a hint shows when project time exceeds presence (US5, FR-019, FR-020). Not
  chosen: no project booking; tasks splitting the presence.
- Q3: Which mode does everyone start with? → A: "aus Zeiteinträgen" for
  everyone from the rollout day; earlier days count as before (FR-016).
  Not chosen: Stempeluhr for people with recent records; Stempeluhr for all
  until an admin chooses.

## Assumptions

- Gaps between entries are breaks, not working time; with switching and the
  gapless start, gaps only appear where the person wants them. Short gaps are
  not counted as work (no tolerance) — the old idea that a delayed start goes
  at the employee's expense is replaced by tools that avoid the gap.
- The break hint follows ArbZG § 4 (30 minutes after six hours, 45 after
  nine); the app does not insert breaks.
- Recording start, end and duration of each working day (BAG, 13 September 2022) is met in both modes: by clock records or by the entries.
- The switch keeps the rules of `specs/008`: the booked entry is a normal
  entry that can be edited, moved or deleted with undo (`specs/009`).
- "Today" and calendar days are the server's `TZ`, as everywhere.
- Business trips stay a Stempeluhr feature; in the entries mode the entries
  themselves show what was done.
- Reports, exports and invoices keep using entries as today; only the
  attendance views change their source per mode.
- Clocking out ends a running task too (FR-021): presence is over, and project
  time beyond presence would only raise the hint of FR-020. This default was
  not asked; it follows from Q2.
