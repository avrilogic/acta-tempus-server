# Feature Specification: Edit a running timer and start it in the past

**Feature Branch**: `008-running-timer` (work happens on `main`; the name labels the folder)

**Created**: 2026-12-05

**Status**: Built 2026-12-05 (see `tasks.md`)

**Input**: Feedback from daily use: the fields of a running session cannot be
filled in one after another while the clock runs, only at the end. The start
time cannot be changed without stopping the timer. The most frequent case is a
forgotten start: the time before then needs an isolated entry, because no entry
can start earlier and run into the present.

## Context

The timer is server state shared by every device of a user (feature
multi-node, `timer.*`). While it runs, the top bar lets the user change its
project and nothing else; description and activity can only be set through
the API. The dashboard shows the running time and the project. Everything
else is filled in after stopping, in the dialog of the booked entry. A timer
always starts "now".

## User Scenarios & Testing _(mandatory)_

### User Story 1 - Fill in a running timer step by step (Priority: P1)

While the timer runs, the user opens it and sets or changes project,
activity, description and whether it is billable. The changes are saved to
the timer at once and are there on every device; stopping books them.

**Why this priority**: This is the daily case: notes are written while the
work happens, not reconstructed at the end.

**Independent Test**: Start a timer, open the running timer, type a
description and pick an activity, close; reload on another device: the
description and activity are there; stop: the booked entry carries them.

**Acceptance Scenarios**:

1. **Given** a running timer, **When** the user opens it from the top bar or
   the dashboard and changes the description, **Then** the timer keeps
   running and the description is saved without stopping it.
2. **Given** a running timer with a description and an activity, **When** it
   is stopped, **Then** the booked entry has that description, activity and
   billable flag.
3. **Given** a running timer on the dashboard, **When** the user types in the
   "what are you working on" field and leaves it, **Then** the description is
   saved to the timer.
4. **Given** the timer was changed on another device in between, **When** the
   user saves, **Then** they see the conflict message and the current state;
   nothing is overwritten silently.

---

### User Story 2 - Change the start time of a running timer (Priority: P1)

The user corrects when the running timer started: earlier (forgot to start)
or later (something came up). The elapsed time follows the new start.

**Why this priority**: Without it the user stops, edits and restarts, which
breaks the running timer and the cross-device state.

**Independent Test**: Start a timer, set its start 20 minutes earlier: the
clock shows about 20 minutes more and keeps running; stop: the entry starts
at the new time and lasts about 20 minutes.

**Acceptance Scenarios**:

1. **Given** a timer running since 10:00, **When** the user sets the start to
   09:40, **Then** the timer shows 20 more minutes and keeps running.
2. **Given** a timer running since 10:00 with no pause, **When** the user sets
   the start to 10:15 at 10:30, **Then** the timer shows 15 minutes.
3. **Given** a paused timer, **When** the start is moved earlier, **Then** the
   recorded time grows by the same amount and the timer stays paused.
4. **Given** any timer, **When** the user sets a start in the future or one
   that would make the recorded time negative, **Then** the change is refused
   with a message and the timer is unchanged.

---

### User Story 3 - Start a timer in the past (Priority: P1)

The user forgot to start the timer. They start it with a start time in the
past, e.g. "15 minutes ago" or "at the end of my last booking", and it runs
from there into the present.

**Why this priority**: The most frequent case; today it
forces a separate entry for the time before.

**Independent Test**: With no timer running, start one at "end of last
booking" or at 08:30: the timer shows the time since then and runs on.

**Acceptance Scenarios**:

1. **Given** no running timer, **When** the user starts the timer with start
   time 08:30 at 09:00, **Then** a timer runs showing 30 minutes.
2. **Given** a booking today that ended at 11:45, **When** the user picks
   "since end of last booking", **Then** the start is 11:45.
3. **Given** the "new entry" dialog, **When** the user chooses "still running"
   instead of a duration or end, **Then** saving starts a timer with that
   project, activity, description, billable flag and start time instead of
   creating a finished entry.
4. **Given** a start more than 24 hours ago or in the future, **When** the user
   starts, **Then** it is refused with a message.
5. **Given** a timer already running, **When** the user tries to start another,
   **Then** it is refused as today ("a timer is already running").

### Edge Cases

- Start moved earlier than a pause: the recorded time grows by the shift; the
  pause stays a pause (the timer does not reconstruct segments).
- The start crosses midnight (e.g. started yesterday 23:30): allowed within 24
  hours; the booked entry belongs to the day of its start.
- The project of a running timer is set to "done" or deleted: unchanged from
  today (deleting a project removes its timer by cascade).
- Two devices edit the running timer at once: the second save gets the
  conflict and then shows the current state (optimistic version, as today).
- The device clock is wrong: start times are interpreted as the user's local
  wall-clock time and checked against the server's clock.

## Requirements _(mandatory)_

### Functional Requirements

- **FR-001**: Users MUST be able to change project, activity, description and
  billable flag of a running or paused timer without stopping it.
- **FR-002**: Users MUST be able to change the start time of a running or
  paused timer; the recorded time changes by exactly the shift of the start.
- **FR-003**: The system MUST refuse a start time in the future, more than 24
  hours before now, or one that makes the recorded time negative.
- **FR-004**: Users MUST be able to start a timer with a start time in the
  past (within 24 hours), from the timer itself and from the "new entry"
  dialog ("still running").
- **FR-005**: The start dialog MUST offer quick choices: now, 5/15/30 minutes
  ago, and the end of the user's last booking today when there is one.
- **FR-006**: Stopping MUST book everything set on the timer: project,
  activity, description, billable flag (project default when never set),
  start and recorded time.
- **FR-007**: Every change MUST reach the user's other devices like the other
  timer changes do, and a stale change MUST be refused (conflict), not
  applied.

### Key Entities

- **Timer**: one per user; project, activity, description, billable flag
  (unset means the project's default), first start, start of the running
  segment, recorded time of finished segments, version.

## Success Criteria _(mandatory)_

### Measurable Outcomes

- **SC-001**: A forgotten start is corrected in one dialog without stopping,
  creating a second entry, or losing the running timer.
- **SC-002**: Description and activity typed while the timer runs are on the
  booked entry in 100% of the e2e runs.
- **SC-003**: Changing the start of a running timer changes the recorded time
  by the shift, to the second, in the API tests.

## Clarifications

### Session 2026-12-05

Decided by the implementer:

- Q: How far back may a timer start? → A: 24 hours. Enough for "forgot to
  start this morning" and a session over midnight; a wrong date (yesterday
  instead of today) is caught instead of booking 25 hours.
- Q: What happens to pauses when the start moves? → A: The shift is added to
  (or taken from) the recorded time; pauses stay as they were.
- Q: Billable on the timer? → A: Yes, as an optional flag; unset means the
  project's default, as when stopping today.
- Q: Attachments on a running timer? → A: Not in this feature: they attach to
  the booked entry after stopping, as today.

## Assumptions

- The start time typed is the user's local wall-clock time; the server checks
  it against its own clock with a small tolerance for clock drift.
- The existing conflict handling (version per change) is kept for every new
  change.
