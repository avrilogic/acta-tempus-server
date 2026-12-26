# Tasks: Edit a running timer and start it in the past

**Input**: [spec.md](spec.md), [plan.md](plan.md) · **Status**: all done 2026-12-05

## Phase 1: Server

- [x] T001 Migration `0005_timer_billable.sql`: `active_timers.billable` (nullable)
- [x] T002 `timer.start` takes `startedAt` (≤ now + 60 s, ≥ now − 24 h) and `billable`
- [x] T003 `timer.update` takes `startedAt` (D1, D2) and `billable`; `shiftStart()`
- [x] T004 `timer.stop` books `billable ?? project default`
- [x] T005 `TimerState.billable`

## Phase 2: User story 1 – fill in while running (P1)

- [x] T006 `stopwatch.update(meta)` throws for the dialog; getters `billable`, `startedAt`, `serverNow()`
- [x] T007 `TimerDialog.svelte` edit mode: project, activity, start, description, billable, stop & book
- [x] T008 Top bar: clock opens the dialog, pencil while running
- [x] T009 Dashboard: description field and "since … · edit"

## Phase 3: User story 2 – change the start (P1)

- [x] T010 Start date/time in the dialog with preview of the recorded time and validation

## Phase 4: User story 3 – start in the past (P1)

- [x] T011 Start mode of the dialog with quick choices (now, 5/15/30 min, end of last booking)
- [x] T012 Entry dialog mode "läuft noch" (new entries)
- [x] T013 Dashboard link "Mit Startzeit starten…"

## Phase 5: Tests and docs

- [x] T014 `e2e/api.spec.ts`: start in the past, shift running and paused, refusals, stop
- [x] T015 `e2e/running-timer.spec.ts`: four browser flows
- [x] T016 i18n de/en, `CLAUDE.md`, `specs/README.md`
