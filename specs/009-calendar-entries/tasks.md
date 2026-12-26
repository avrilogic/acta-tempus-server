# Tasks: Calendar with time entries, context menus and moving entries

**Input**: [spec.md](spec.md), [plan.md](plan.md) · **Status**: all done 2026-12-05

## Phase 1: User story 1 – the day in the edit dialog (P1)

- [x] T001 `entries.update` sets `date` from a new start; `entries.create` derives it from the start
- [x] T002 Entry dialog builds the start from local date parts (no UTC midnight)
- [x] T003 `remindMissingTime` matches a day range
- [x] T004 Test: api (day follows the start) and browser (edit dialog moves to yesterday)

## Phase 2: User story 2 – week view (P1)

- [x] T005 `entries.list` (own entries, ≤ 43 days)
- [x] T006 `CalendarWeek.svelte`: time axis, blocks, overlaps, totals, now line, running timer
- [x] T007 Month view moved to `CalendarMonth.svelte`, booked hours per day, click opens the week
- [x] T008 Calendar page: views, navigation, address, loading without flashing

## Phase 3: User story 3 – menus (P1)

- [x] T009 `entry-actions.ts` with undo notices
- [x] T010 `EntryMenuItems`, `EntryContextMenu`, `EntryMenuButton`, `MoveEntryDialog`
- [x] T011 Menus on calendar blocks, dashboard rows, week grid rows
- [x] T012 Menus on free time (week) and days (month)

## Phase 4: User story 4 – drag (P2)

- [x] T013 Drag with 15-minute steps, ghost, Escape, optimistic position; Alt+arrows

## Phase 5: Tests and docs

- [x] T014 `e2e/calendar.spec.ts` (seven flows), adapted `api.spec.ts` calendar page check
- [x] T015 i18n de/en, `CLAUDE.md`, `specs/README.md`
