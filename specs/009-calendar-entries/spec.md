# Feature Specification: Calendar with time entries, context menus and moving entries

**Feature Branch**: `009-calendar-entries` (work happens on `main`; the name labels the folder)

**Created**: 2026-12-05

**Status**: Built 2026-12-05 (see `tasks.md`)

**Input**: Rework the calendar: a right-click menu on entries, and entries that
can be moved, for example when booked on the wrong day. There is also a bug: the
edit dialog cannot change the day of an entry.

## Context

The calendar (`/calendar`) is a month of attendance: absences, holidays and
the balance per day. It shows no time entries. Entries are seen on the
dashboard (today), in the week grid (`/time`, hours per project and day) and
in reports. The entry dialog has a date field, but changing it does not move
the entry: the entry keeps its old day in every list.

## User Scenarios & Testing _(mandatory)_

### User Story 1 - Change the day of an entry in the dialog (Priority: P1)

The user opens an entry booked on the wrong day, changes the date and saves.
The entry is on the new day everywhere: dashboard, week grid, calendar,
reports and exports.

**Why this priority**: It is a bug in the most basic correction.

**Independent Test**: Edit an entry of today, set the date to yesterday,
save: it is gone from today's list and appears on yesterday in the week grid.

**Acceptance Scenarios**:

1. **Given** an entry of today, **When** the date is set to yesterday in the
   edit dialog and saved, **Then** the entry belongs to yesterday in every
   view, with the same start time of day, duration and other fields.
2. **Given** an entry, **When** only the start time is changed, **Then** it
   stays on its day.

---

### User Story 2 - See entries in a week calendar (Priority: P1)

The calendar has a week view: one column per day, the hours of the day
down the side, each entry a block from its start for its duration, labelled
with project and description and coloured by customer. The month view stays
and also shows the booked hours of each day.

**Why this priority**: Moving an entry needs a place where it is seen in time.

**Independent Test**: Open the calendar in week view: every own entry of the
week appears on its day at its time; switching weeks and to the month works.

**Acceptance Scenarios**:

1. **Given** entries this week, **When** the week view opens, **Then** each
   appears in its day column at its start with a height from its duration.
2. **Given** overlapping entries, **When** shown, **Then** they sit side by
   side, none hidden.
3. **Given** the running timer, **When** the week view shows today, **Then**
   it appears as a growing block up to now.
4. **Given** the month view, **When** a day has bookings, **Then** the day
   shows its booked hours; clicking a day opens that week.

---

### User Story 3 - Context menu on entries and days (Priority: P1)

Right-click (or long-press on touch, or the "…" button) on an entry opens a
menu: edit, duplicate, move to the previous/next day or to a chosen date,
continue (start a timer on the same project, activity and description),
attachments, mark billable/internal, delete. Right-click on an empty slot of
the week opens: new entry here, start a timer from here (today, in the past
only), and on a day of the month: new entry on this day, show week. The same
entry menu is available wherever entries are listed (dashboard, week grid).

**Why this priority**: A right-click menu was asked for; it puts the common
corrections one click away.

**Independent Test**: Right-click an entry, choose "Move to next day": the
entry moves; "Undo" in the notice moves it back.

**Acceptance Scenarios**:

1. **Given** an entry, **When** the user right-clicks it, **Then** the menu
   opens at the pointer with the actions the user is allowed to do.
2. **Given** an entry, **When** "move to next day" is chosen, **Then** it is
   on the next day at the same time, and a notice offers to undo.
3. **Given** an entry, **When** "duplicate" is chosen, **Then** a copy is
   created right after the original (start = end of the original), same
   project, activity, description, billable flag.
4. **Given** a running timer, **When** "continue" is chosen on an entry,
   **Then** the action is unavailable (one timer at a time).
5. **Given** an empty slot today at 14:00 (in the past), **When** "start timer
   from here" is chosen, **Then** a timer runs since 14:00 (feature 008).
6. **Given** keyboard use, **When** an entry has focus and the context-menu
   key or Shift+F10 is pressed, **Then** the menu opens.

---

### User Story 4 - Drag an entry to another day or time (Priority: P2)

In the week view the user drags an entry to another day and/or time; it snaps
to 15 minutes and keeps its duration. A notice offers to undo.

**Why this priority**: The fastest way to move; the menu covers the same need.

**Independent Test**: Drag an entry from Monday 09:00 to Tuesday 10:00: it
is saved there; undo puts it back.

**Acceptance Scenarios**:

1. **Given** an entry, **When** dragged to another column and dropped, **Then**
   it is saved on that day at the dropped time (15-minute steps), same
   duration.
2. **Given** a drag, **When** Escape is pressed or it is dropped outside,
   **Then** nothing changes.
3. **Given** an entry of another user (admin view) or a failed save, **When**
   dropped, **Then** it returns to its place and an error is shown.

### Edge Cases

- An entry that runs past midnight: shown until the end of its day; it belongs
  to the day of its start.
- Moving an entry of another user is allowed only with the right to edit any
  entry, as in the dialog; the owner is notified as today.
- Moving changes only start and day, never duration, project or description.
- The calendar shows the current user's own entries; an admin moves others'
  entries from the week grid or reports, not here.
- Small screens: the week view scrolls horizontally; long-press opens the menu.

## Requirements _(mandatory)_

### Functional Requirements

- **FR-001**: Saving an entry with a changed date or start MUST put it on the
  day of its new start in every view and export.
- **FR-002**: The calendar MUST offer a week view with the user's entries
  placed by start and duration, and the existing month view with booked hours
  per day added.
- **FR-003**: Entries MUST have a context menu (right-click, long-press,
  keyboard, and a visible button) with: edit, duplicate, move to previous day,
  move to next day, move to a date, continue as timer, attachments, toggle
  billable, delete (with confirmation).
- **FR-004**: The same entry menu MUST be available in the dashboard list and
  the week grid.
- **FR-005**: Empty slots and days MUST have a context menu: new entry at that
  time/day, start timer from that time (only today and in the past), show the
  week (month view).
- **FR-006**: Users MUST be able to drag an entry to another day and time in
  the week view, snapping to 15 minutes, keeping its duration.
- **FR-007**: Every move MUST offer an undo that restores the previous start
  and day.
- **FR-008**: Moves MUST follow the same permissions and notifications as
  editing an entry in the dialog.

### Key Entities

- **Time entry**: start (instant), day (the calendar day of its start),
  duration, project, activity, description, billable.

## Success Criteria _(mandatory)_

### Measurable Outcomes

- **SC-001**: An entry booked on the wrong day is moved in at most two clicks
  (right-click, "next/previous day") or one drag.
- **SC-002**: After any edit, the entry's day equals the calendar day of its
  start in 100% of entries (e2e check over the API).
- **SC-003**: Every menu action has an e2e test that drives the browser.

## Clarifications

### Session 2026-12-05

Decided by the implementer:

- Q: Which "calendar" is meant: the month of attendance, or the week grid? →
  A: Both get the entry menu; the calendar page gains a week view with entries
  (the place to move them) and keeps its month of attendance.
- Q: Does moving keep the time of day? → A: Yes, for "previous/next day" and
  "move to date"; dragging sets the dropped time.
- Q: Resize by dragging the lower edge? → A: Not in this feature; duration is
  changed in the dialog.

## Assumptions

- The day of an entry is always the calendar day of its start in the server's
  time zone (`TZ`, the same on every pod).
- Absences are recorded on the attendance page as today; the calendar menu
  links there instead of duplicating the absence forms.
