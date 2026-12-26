# Implementation Plan: Edit a running timer and start it in the past

**Branch**: `008-running-timer` (on `main`) | **Date**: 2026-12-05 | **Spec**: [spec.md](spec.md)

## Summary

The timer row (`active_timers`) already carries project, activity and
description and is changed through `timer.update` with an optimistic version.
The feature adds the start time and a billable flag to that change, lets
`timer.start` take a start in the past, and gives the user one dialog for both
(start with a start time / edit the running timer) plus a description field in
the dashboard's timer card.

## Technical Context

SvelteKit 2, Svelte 5 runes, tRPC v11, Drizzle on PostgreSQL. No new
dependency. One additive migration (`0005_timer_billable.sql`).

## Constitution Check

| Principle                | Touched | How it holds                                                                                                                                                                                        |
| ------------------------ | ------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| I. Stateless replicas    | yes     | The timer stays a database row; every change publishes the `timer` event as before, so other pods and devices follow.                                                                               |
| II. Access on the server | yes     | `timer.*` act on the caller's own row only; a new project is checked against the organisation (`projectFor`).                                                                                       |
| III. Bookings never lost | yes     | Moving the start never loses recorded time silently: the shift is exact, a shift that would leave less than nothing is refused. Stop still books in one transaction.                                |
| IV. Time is unambiguous  | yes     | Start times are epoch ms checked against the server clock (60 s tolerance); the client derives the display from `startedAt`, `segmentStartedAt`, `accumulatedMs` and the server offset.             |
| V. Tests drive the flows | yes     | `e2e/api.spec.ts` (timer start in the past, shift, refusals, stop) and `e2e/running-timer.spec.ts` (browser: start 15 min ago, fill in while running, "still running" entry, future start refused). |
| VI. German UI            | yes     | All texts through `i18n` (`timer.*`, `entry.runningMode` …); server error messages stay German like the existing ones of `timer.ts`.                                                                |

## Decisions

- **D1 Shift rule.** `delta = oldStart − newStart`. Running: the current
  segment's start moves by `delta`; if that would lie in the future, the rest
  comes off the finished segments. Paused: `accumulatedMs += delta`. Refused
  when the recorded time would become negative. Pauses are not reconstructed
  (the row does not keep them). `shiftStart()` in `timer.ts`.
- **D2 Read, then conditional write.** `timer.update` with `startedAt` reads
  the row at the client's version and writes through the existing `change()`
  with the same version condition, so a concurrent change still gives 409.
- **D3 24 hours back.** `MAX_BACKDATE_MS`; enforced for a new start only, so an
  unchanged start of a long-running timer is never refused.
- **D4 Billable on the timer** as a nullable column: null keeps today's
  behaviour (project default at stop). Additive, old code ignores it.
- **D5 One dialog** (`TimerDialog.svelte`) for start and edit, opened from the
  top-bar clock, a pencil next to it, the dashboard ("since 09:12 · edit",
  "start with a start time…") and from free time in the week calendar
  (specs/009). Only changed fields are sent; the start only if it changed, with
  seconds kept for an untouched or quick-chosen start.
- **D6 "Still running" in the entry dialog** is a third mode next to duration
  and end time, for new entries only; saving starts the timer instead of
  booking.
- **D7 Description inline** on the dashboard's timer card, saved on blur or
  Enter, Escape restores; another device's change shows unless the field has
  focus.

## Project Structure

```text
drizzle/0005_timer_billable.sql
src/lib/server/trpc/routers/timer.ts     # startedAt/billable on start and update, shiftStart()
src/lib/stopwatch.svelte.ts              # start(projectId, opts), update(meta), billable, startedAt
src/lib/components/TimerDialog.svelte    # start with a start time / edit the running timer
src/lib/components/ActivityPicker.svelte # activity chips shared with the entry dialog
src/lib/components/SaveEntryModal.svelte # mode "still running"
src/lib/datetime.ts                      # input helpers, lastBookingEnd()
src/routes/+layout.svelte                # hosts the dialog, clock button, pencil
src/routes/+page.svelte                  # description field and links in the timer card
```

## Coverage

| Requirement | Implementation                                                    | Test                                       |
| ----------- | ----------------------------------------------------------------- | ------------------------------------------ |
| FR-001      | `timer.update` (+ billable), TimerDialog, dashboard field         | running-timer: fills in … while it runs    |
| FR-002      | `shiftStart()`                                                    | api: timer start in the past …             |
| FR-003      | `checkStart()`, `shiftStart()` refusals, dialog validation        | api; running-timer: refuses a future start |
| FR-004      | `timer.start` `startedAt`; TimerDialog; entry dialog "läuft noch" | running-timer: forgotten timer, new entry  |
| FR-005      | quick choices incl. `lastBookingEnd()`                            | running-timer: 15 minutes in the past      |
| FR-006      | `timer.stop` books `row.billable ?? project.billable`             | api: stop books everything                 |
| FR-007      | `change()` with version + `publishUserEvent`                      | api: stale version → 409                   |
