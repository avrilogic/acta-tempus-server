# Implementation Plan: Calendar with time entries, context menus and moving entries

**Branch**: `009-calendar-entries` (on `main`) | **Date**: 2026-12-05 | **Spec**: [spec.md](spec.md)

## Summary

The bug: `entries.update` changed `startedAt` but never `date`, the column
every list filters and groups by, so an entry stayed on its old day. The fix
derives `date` from the start on every write. On top: a week view of the
calendar with the user's entries on a time axis, one entry menu (right-click,
long-press, keyboard, "…" button) shared by the calendar, the dashboard and
the week grid, drag to move with undo, and menus on free time and on days of
the month.

## Technical Context

No new dependency: shadcn-svelte context and dropdown menus (bits-ui),
svelte-sonner for undo notices. No migration. One new query `entries.list`
(own entries in a range of at most six weeks), because the layout carries only
the last 90 days.

## Constitution Check

| Principle                | Touched | How it holds                                                                                                                                                                     |
| ------------------------ | ------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| II. Access on the server | yes     | Every menu action goes through `entries.create/update/delete` with their checks and owner notifications; `entries.list` returns the caller's own entries in their organisation.  |
| III. Bookings never lost | yes     | A move changes start and day only, never duration or other fields; every move, copy and billable change offers an undo; deleting asks first.                                     |
| IV. Time is unambiguous  | yes     | `date` = the instant of the start, as `timer.stop` and `entries.create` already wrote it; the reminder of missing bookings now matches a day range instead of midnight equality. |
| V. Tests drive the flows | yes     | `e2e/api.spec.ts` (day follows the start, `entries.list`), `e2e/calendar.spec.ts` (edit dialog day, menu move + undo, drag, Escape, free time, "…" duplicate, month).            |
| VI. German UI            | yes     | `entryMenu.*`, `calendar.*` in de/en.                                                                                                                                            |

## Decisions

- **D1 `date` follows `startedAt`.** `entries.update` sets `date` whenever the
  start changes; `entries.create` derives it from the start when one is given
  (a bare `date` stays the legacy form). Existing rows already hold the start
  instant (written by the timer and the dialog), so no data migration.
- **D2 Reminder fix.** `remindMissingTime` compared `date` with midnight and
  never matched an app-written entry; it now uses `[day, next day)`.
- **D3 Week view as default** of `/calendar`; the month of attendance stays as
  the second view with booked hours per day. View and date in the address
  (`?view=week&date=YYYY-MM-DD`, shallow `replaceState`).
- **D4 One menu, two primitives.** `EntryMenuItems.svelte` renders the items
  for `ContextMenu` or `DropdownMenu` (as `ProjektAktionenItems` does);
  `EntryContextMenu` wraps any row, `EntryMenuButton` is the "…" button.
- **D5 Actions in one module** (`entry-actions.ts`): move, duplicate, billable,
  continue, delete — each with a notice; undo for 10 s (the default 4 s was too
  short to reach the button in manual testing).
- **D6 Drag for mouse and pen only.** Touch scrolls the week and long-presses
  for the menu. 15-minute steps, duration kept, Escape cancels, the block shows
  at its new place until the list has reloaded. Alt+arrows move a focused
  entry by a day or 15 minutes.
- **D7 Overlaps side by side** (`placeOverlapping()` in `calendar-layout.ts`,
  clusters of chained overlaps share their column count).
- **D8 Free time.** Right-click in a day column: new entry at that time, timer
  from that time (today and within 24 h, through the dialog of specs/008).
  Double-click: new entry there. On a day of the month: new entry (09:00),
  show week, record absence (link to `/attendance`).

## Project Structure

```text
src/lib/server/trpc/routers/entries.ts         # update derives date; list query
src/lib/server/entries-query.ts                # option `mine`
src/lib/server/reminders.ts                    # day range
src/lib/entry-actions.ts                       # move, duplicate, billable, continue, delete
src/lib/calendar-layout.ts                     # placeOverlapping, snapMinutes
src/lib/components/entries/                    # EntryMenuItems, EntryContextMenu, EntryMenuButton, MoveEntryDialog
src/lib/components/calendar/CalendarWeek.svelte
src/lib/components/calendar/CalendarMonth.svelte  # the former page, plus booked hours and day menu
src/routes/calendar/+page.svelte               # views, navigation, loading
src/routes/+page.svelte, src/routes/time/+page.svelte  # entry menu on their rows
```

## Coverage

| Requirement | Implementation                           | Test                                                  |
| ----------- | ---------------------------------------- | ----------------------------------------------------- |
| FR-001      | D1                                       | api: a new start moves the day; calendar: edit dialog |
| FR-002      | CalendarWeek, CalendarMonth booked hours | calendar: week, month                                 |
| FR-003      | EntryMenuItems + wrappers                | calendar: context menu, "…" menu                      |
| FR-004      | dashboard and week grid rows             | calendar: dashboard "…" menu                          |
| FR-005      | slot and day menus                       | calendar: free time, month day menu                   |
| FR-006      | drag in CalendarWeek                     | calendar: drag, Escape                                |
| FR-007      | undo notices                             | calendar: menu move + undo                            |
| FR-008      | all writes through `entries.*`           | existing permission tests                             |
