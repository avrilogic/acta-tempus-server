# Contract: UI components and test hooks

German texts through `i18n.t()` (keys in `src/lib/i18n/messages/{de,en}.ts`).
`data-testid` values are the hooks the e2e tests use; they are part of the
contract.

## Header: `src/lib/components/clock/`

| Component              | Props                                                | Shows                                                                                                                                                         |
| ---------------------- | ---------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `HeaderClock.svelte`   | `mode`, `projects`, `customers`, `organization`      | `TaskTimer` in the entries mode, `PresenceClock` in the clock mode (FR-014)                                                                                   |
| `TaskTimer.svelte`     | `projects`, `customers`, `internalLabel`, `compact?` | the header stopwatch moved out of `+layout.svelte` (time, project picker, play/pause/edit/stop), plus switching and the gapless start                         |
| `PresenceClock.svelte` | `projects`, `customers`, `internalLabel`             | time present today, clock in/out, menu (business trip, task timer start, "Eintrag nachtragen"), a running task as second line, yesterday's open record dialog |

`TaskTimer` keeps the existing hooks (`.sw`, `stopwatch-time`,
`stopwatch-project`, `stopwatch-edit`) and adds:

| Hook                   | Element                                                                  |
| ---------------------- | ------------------------------------------------------------------------ |
| `timer-play`           | the play button when idle (today's primary button)                       |
| `timer-play-last-end`  | "ab HH:MM" next to it; only when `lastBookingEnd` is today (FR-005)      |
| `timer-switch-details` | footer of the project picker while a timer runs: "Wechseln mit Details…" |

While a timer runs or is paused, choosing a project in `stopwatch-project`
calls `switchTask(projectId)`; choosing the running project does nothing.

`PresenceClock` hooks: `presence-clock`, `presence-clock-in`,
`presence-clock-out`, `presence-menu`, `presence-task` (the task line),
`presence-task-start` (menu item).

## Sidebar: `src/lib/components/DaySummary.svelte`

Replaces `StempeluhrWidget` in the navigation. Props: `active`. Reads
`attendance.today()` through `browserQuery`, ticks while the counted source
runs (timer in the entries mode, open record in the clock mode). Shows worked
today, target, saldo, a progress bar, the label `recording.mode.entries`
("aus Zeiteinträgen") or `recording.mode.clock` ("Stempeluhr"), links to
`/attendance`. No buttons. Hook: `day-summary`, with `data-mode`.

## Timer actions: `src/lib/timer-actions.ts`

```text
switchTask(projectId, details?)  → Promise<boolean>
    timer.switch; toast "Gewechselt zu {project} — {previous} gebucht ({duration})"
    with "Rückgängig" for UNDO_MS (10 s); undo calls timer.undoSwitch and
    refreshAll(); on 409 the toast says "Rückgängig ist nicht mehr möglich."
startFromLastEnd(projectId, end) → Promise<boolean>
    stopwatch.start(projectId, { startedAt: end })
```

The toast uses `svelte-sonner` like `entry-actions.ts`; its action button has
the label `entryMenu.undo` ("Rückgängig").

## `TimerDialog.svelte`

`TimerDialogRequest.mode` gains `'switch'`: title "Zur nächsten Aufgabe
wechseln", fields project, activity, description, billable (no start time:
the switch happens now), submit "Wechseln" (`timer-dialog-submit`).

## Attendance page: `src/routes/attendance/+page.svelte`

| Part              | Entries mode                                                                                                               | Clock mode                      |
| ----------------- | -------------------------------------------------------------------------------------------------------------------------- | ------------------------------- |
| Day card          | worked today, target, saldo, first start, last end, breaks; no clock buttons (FR-011); note "aus Zeiteinträgen · {source}" | as today, plus breaks and hints |
| Time-account rows | begin, end, worked, break, target, saldo; blocks as tooltip                                                                | as today, plus break            |
| Hints             | chips `day-hint-break`, `day-hint-continuous`, `day-hint-open-timer`, `day-hint-projects` per row                          | same                            |
| Other source      | days counted in the other mode show the uncounted value muted with "zählt nicht"                                           | same                            |

The source note names why: `recording.source.person` ("eigene Einstellung"),
`recording.source.model` ("Modell {name}"), `recording.source.organisation`
("Standard der Organisation").

`?user=<id>`: admins of team organisations get a member picker
(`attendance-member`) and see that member's days read-only (FR-017).

## Settings

| Place                           | Component                                             | Content                                                                                                                              |
| ------------------------------- | ----------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| `/settings/worktime`            | `worktime/RecordingSettingsCard.svelte`               | organisation default with its timeline ("ab Datum: Modus"); list of models with mode today, hours, days, leave days, people          |
|                                 | `worktime/WorkModelDialog.svelte`                     | create / edit a model; its mode timeline                                                                                             |
| `/settings/users`               | column "Erfassung", `worktime/RecordingDialog.svelte` | a member's rows: from date, model (or none), own mode (follow / entries / clock), "Vertragszeile mit den Werten des Modells anlegen" |
| `/settings/worktime` (personal) | `worktime/RecordingSettingsCard.svelte` (`personal`)  | the owner's own mode with a valid-from date (the default of a one-person organisation), no models                                    |
| contract dialogs                | `WorkContractsPanel.svelte`, `settings/users`         | new rows prefilled from `worktime.contractDefaults` (R12)                                                                            |

Hooks: `recording-default`, `model-row`, `model-create`, `recording-member`
(per member row), `recording-dialog`.

Date fields use `$lib/components/datetime` (`DateInput`), never the browser's
date input (CLAUDE.md convention).

## Built differently (2026-12-06)

- The play buttons are `timer-play` and `timer-play-last-end`: `timer-start-now`
  is already a quick choice of the timer dialog.
- A personal organisation sets its mode in the same card on
  `/settings/worktime` (its default is the owner's mode); there is no separate
  profile card.
- The dashboard's large task timer is shown only in the entries mode; in the
  clock mode the header's Stempeluhr is the one clock.
- `/attendance` is titled "Arbeitszeit" in both modes.
- Contract rows are prefilled asynchronously only when the source is a model;
  the current row and the organisation's values are set at once as before, so
  a typed value is never overwritten.
- `PresenceClock` reuses `UnresolvedDialog` (yesterday's open record), which
  `HeaderClock` mounts in both modes.
