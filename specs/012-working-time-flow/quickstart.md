# Quickstart: validating the working-time flow

How to check that the feature works, by hand and with the test suites.
Interfaces: [contracts/trpc.md](contracts/trpc.md),
[contracts/ui.md](contracts/ui.md); data: [data-model.md](data-model.md).

## Prerequisites

```powershell
make deps
npm run dev
```

The demo seed (empty database) assigns `kai`, `mira` and `lina` to the model
"Entwicklung" (aus Zeiteinträgen) and `finn` to "Werkstatt" (Stempeluhr).
Members log in with `password123`.

## By hand

1. **Switch without a gap (US1).** As `kai`: start the timer on project A,
   wait a minute, pick project B in the header. Expect the toast "Gewechselt
   zu B — A gebucht (0:01)" with "Rückgängig"; `/time` shows A ending at the
   second B starts. Open the app on a second browser profile as `kai`: the
   header shows B without a reload. Switch again and click "Rückgängig":
   the entry is gone and the timer runs on the previous project with its
   original start.
2. **Gapless start (US2).** Stop the timer. Next to the play button "ab
   HH:MM" shows the end of that entry; click it. The timer shows the time
   since then; stopping books an entry starting exactly there.
3. **Working time from entries (US3).** As `kai`, book 08:00–12:00 and
   12:30–16:30 on a day with an 8-hour target. `/attendance` shows begin
   08:00, end 16:30, worked 8:00, break 0:30, saldo ±0, the note "aus
   Zeiteinträgen · Modell Entwicklung", no clock buttons; the sidebar shows
   the day summary without buttons. Change the second entry to 12:10–16:30:
   the row shows the hint for a missing break (gap < 15 min does not count).
4. **Stempeluhr with projects (US5).** As `finn`: the header shows the
   Stempeluhr. Clock in, start a task from its menu: the task shows as a
   second line inside the same control. Clock out: the task is booked ending
   at the clock-out time. A day with more project time than presence shows
   the hint.
5. **Modes and models (US4).** As `nora` (orgadmin): `/settings/worktime`
   lists both models; set `mira` to the Stempeluhr from tomorrow in
   `/settings/users` → "Erfassung". Today still counts from entries for
   `mira`; tomorrow from the Stempeluhr. Add a contract row for a person of
   "Werkstatt": it is prefilled with 38.5 h, Mon–Fri, 28 days.
6. **Rollout (FR-016).** On a database from before the feature, run the
   migration: every attendance day before today shows the same worked time
   and saldo as before; today counts from entries.

## Rules without a browser — `e2e/worktime-rules.spec.ts`

| #   | Rule                                                                                                      |
| --- | --------------------------------------------------------------------------------------------------------- |
| W1  | 08:00–12:00 and 12:30–16:30 → worked 8:00, break 0:30, first 08:00, last 16:30                            |
| W2  | overlapping 10:00–11:00 and 10:30–11:30 → worked 1:30 (once)                                              |
| W3  | 22:00–02:00 → 2:00 on each of the two days                                                                |
| W4  | 7 h worked with one 20-min gap → `break` hint                                                             |
| W5  | 7 h worked with two 15-min gaps → no hint (both count)                                                    |
| W6  | 7 h worked with three 10-min gaps → `break` and `continuous` (none counts)                                |
| W7  | 9:30 worked with 30 min of breaks → `break` (45 needed)                                                   |
| W8  | 6:30 in one stretch with a 30-min break after it → `continuous`                                           |
| W9  | clock mode: presence 7:00, entries 7:30 → `projectsOverPresence`                                          |
| W10 | mode: person's own mode beats the model, the model beats the organisation, nothing → `entries`            |
| W11 | mode: a model's mode change from 1 March leaves February unchanged                                        |
| W12 | mode: organisation rows `clock` 1970 + `entries` today → yesterday `clock`, today `entries`               |
| W13 | segments: paused 12:00–12:30 → two booking segments; Σ ≠ accumulated → one segment                        |
| W14 | segments: moving the start earlier extends the first segment; after the first pause → refused             |
| W15 | switch instant: entry end = start of the next timer to the millisecond                                    |
| W16 | contract defaults: model when newly assigned, current contract when assigned before it, organisation else |

## API — `e2e/api.spec.ts`

- `timer.switch`: books A ending where B starts; a paused timer books its run
  time; same project books nothing; stale version 409.
- Two parallel `timer.switch` with the same version: one 200, one 409, one
  booked entry.
- `timer.undoSwitch`: restores project, start, pauses; deletes the entry;
  409 after the entry was edited, after another change of the timer, or after
  120 s (simulated by SQL).
- `timer.stop` after a pause returns two entries; `entry` is the last.
- `attendance.clockIn` 409 in the entries mode; `clockOut` books a running
  task.
- `attendance.history` in the entries mode: W1 through tRPC; `userId` of
  another member: 200 for an orgadmin, 403 for a member.
- `worktime.recording.*`, `worktime.models.*`, `worktime.contractDefaults`:
  happy paths and the permission matrix (orgadmin, member, solo).

## Browser — `e2e/working-time.spec.ts`

- Switch from the header picker, the toast, undo; the entries touch.
- "ab HH:MM" appears only after an entry of today and starts there.
- Attendance page in the entries mode: day card and row values of W1, no
  clock buttons, day summary in the sidebar.
- `finn`: Stempeluhr in the header, task line, clock-out books the task.
- Settings: create a model, assign a member, the member's header changes
  clocks after the reload.

`e2e/timer-sync.spec.ts` gains: a switch on the desktop shows on the phone.

## Commands

```powershell
npm run check
npm run lint
E2E_BASE_URL=http://localhost:1 npx playwright test e2e/worktime-rules.spec.ts
```

Full suite locally (see the memory note on the local e2e server): start the
server by hand, warm it up, then

```powershell
$env:E2E_BROWSER_CHANNEL='chrome'; npx playwright test
```

Against two replicas, for the race of two switches:

```powershell
make cluster
```

```powershell
$env:E2E_BASE_URL='http://localhost:3100'; npx playwright test e2e/api.spec.ts -g "switch"
```
