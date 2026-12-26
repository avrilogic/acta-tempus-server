# Tasks: Own date and time inputs — date, time, date and time, date range

**Input**: [spec.md](spec.md), [plan.md](plan.md), [contracts/components.md](contracts/components.md), [research.md](research.md) · **Status**: all done 2026-12-06 (check, lint, 111 e2e tests green; looked at desktop and phone width; not committed)

Phases follow the plan's delivery steps; tests come first in every phase.
`[P]` = can run in parallel (other files, no open dependency); `[USn]` = user
story of the spec.

## Phase 1: Setup

- [x] T001 Copy `src/lib/no-fill.ts` byte for byte from branch `claude/goofy-davinci-5f203b` (plan D11)
- [x] T002 [P] i18n keys `dateInput.*` (labels, hints, errors, calendar and time choice, period, half days) in `src/lib/i18n/messages/de.ts` and `src/lib/i18n/messages/en.ts`

## Phase 2: Foundation — pure module (blocks every story)

- [x] T003 Test: `e2e/date-input-rules.spec.ts` — date grammar (ISO, `19.11`, `19.11.26`, `1911`, `19`, words in both languages, weekdays, `+3`, `31.02.` error, years 1900–2199, English m/d/y), time grammar (`8`, `830`, `0830`, `8:5`, `8.30`, `8 uhr`, `8pm`, `jetzt`, `24:00` error), steps (quarter hour, minute, hour, wrap; day, month with clamping, min/max)
- [x] T004 [P] `src/lib/datetime-input/format.ts`: field order and format hint from `Intl.DateTimeFormat#formatToParts`, `formatDateField`, `formatTimeField`, short and long weekday, `isDayKey`, `isTimeValue`
- [x] T005 `src/lib/datetime-input/parse.ts`: `parseDate(text, { locale, today })`, `parseTime(text, { now })`, `isCompleteDate`, `isCompleteTime` (plan D1, D2), day keys through `src/lib/leave/dates.ts`
- [x] T006 [P] `src/lib/datetime-input/step.ts`: `stepDay`, `stepMonth`, `stepTime`, `clampDay`, `compareDay` (plan D3)

## Phase 3: User stories 1, 2, 4 (date) — type a date, pick it in a calendar, on the phone (P1) 🎯 MVP

**Goal**: one date field with parser, keys, calendar popover / sheet.
**Independent test**: move-entry dialog — type `19.11` + Tab, `gestern`; open the calendar, Page down, Enter, Escape returns the focus; at 390 px the sheet opens and a tap closes it.

- [x] T007 [P] [US1] Test: `e2e/date-inputs.spec.ts` — typing, error, arrows, ISO `.fill()`, weekday, `min`, `disabled`, password-manager attributes
- [x] T008 [P] [US2] Test: `e2e/date-inputs.spec.ts` — calendar opens at the value, Monday first, keys (arrows, Page, Shift + Page, Home/End), Enter, Escape and focus, days after `max` not choosable
- [x] T009 [P] [US4] Test: `e2e/date-inputs.spec.ts` at 390 × 844 — sheet, day ≥ 44 px, tap sets and closes, "Heute"
- [x] T010 [US2] `src/lib/components/datetime/DateCalendar.svelte` + `calendar-keys.ts`: bits-ui `Calendar` from the shadcn parts, `weekStartsOn={1}`, locale, `fixedWeeks`, `minValue`/`maxValue`, caption selects, Page/Shift + Page/Home/End, German nav labels, `aria-current="date"`, period drawing (plan D5)
- [x] T011 [US4] `src/lib/components/datetime/PickerSurface.svelte`: `Popover` on the desktop, `Drawer` under 768 px, title, footer snippet, focus back to the trigger (plan D6)
- [x] T012 [US1] `src/lib/components/datetime/ParsedField.svelte`, `DateField.svelte`, `DateInput.svelte` + `index.ts`: text field (`Input`, `noFill`, `inputmode="decimal"`), live commit of complete forms, commit on blur/Enter, error with `aria-describedby`, hidden hint, weekday, keys, Alt + ↓, calendar button with the full date in its name, `name` hidden input (plan D1, D3, D4, D8)
- [x] T013 [US1] Move to a date: `src/lib/components/entries/MoveEntryDialog.svelte` (Enter still submits)
- [x] T014 [P] [US1] Contract valid-from: `src/lib/components/WorkContractsPanel.svelte`, `src/routes/settings/users/+page.svelte`

## Phase 4: User stories 3, 4 (time) — type and pick a time (P1)

**Goal**: time field with parser, quarter-hour keys, hour/minute choice; date with time.
**Independent test**: entry dialog — `830`, `8:5`, `1745`, `25:00`; clock → 9 → 45 = `09:45`; at 390 px the sheet with large buttons.

- [x] T015 [P] [US3] Test: `e2e/date-inputs.spec.ts` — time typing, error, arrows with and without Shift, the choice (hour → minute, "Jetzt"), phone sheet
- [x] T016 [US3] `src/lib/components/datetime/TimePickerPanel.svelte`: hour grid, minute grid, back, "Jetzt", roving focus, `aria-pressed` (plan D7)
- [x] T017 [US3] `src/lib/components/datetime/TimeInput.svelte`: like `DateInput` with `inputmode="numeric"`, `step`, `minuteStep` (plan D3, D8)
- [x] T018 [US3] `src/lib/components/datetime/DateTimeInput.svelte`: group with label, `bind:date`, `bind:time` (plan D10)
- [x] T019 [US6] Entry dialog `src/lib/components/SaveEntryModal.svelte` (date + start, end) and timer dialog `src/lib/components/TimerDialog.svelte` (quick choices still set the fields)
- [x] T020 [P] [US6] Time clock `src/lib/components/StempeluhrWidget.svelte` (resolve time) and attendance `src/routes/attendance/+page.svelte` (clock in / out)

## Phase 5: User story 5 — period with half days (P2)

**Goal**: `DateRangeInput` for export, screenshots, special days and the leave dialog of 010.
**Independent test**: export — calendar, 16th and 20th → "5 Tage"; a start after the end moves the end; half days on `/dev/inputs`.

- [x] T021 [P] [US5] Test: `e2e/date-inputs.spec.ts` — period by two clicks, typed start moves the end, end before start error, day count, `toDisabled`, half days (two choices, one for a single day)
- [x] T022 [US5] `src/lib/components/datetime/DateRangeInput.svelte` (plan D9) and the dev-only page `src/routes/dev/inputs/` (plan D12)
- [x] T023 [US5] Report export `src/routes/reports/+page.svelte` and screenshot cleanup `src/lib/components/files/ScreenshotsGallery.svelte`
- [x] T024 [US5] Special days `src/lib/components/leave/SpecialDaysPanel.svelte` (end disabled for yearly days)

## Phase 6: User story 6 — every field replaced, polish

- [x] T025 [US6] Grep `src/` for `type="date"`, `type="time"`, `datetime-local`, `type="month"`, `type="week"`: none left; `src/lib/datetime.ts` comments name the new fields
- [x] T026 [US6] Adjust existing specs to the shown value (`e2e/calendar.spec.ts`, `e2e/running-timer.spec.ts`, `e2e/leave.spec.ts`, others found by the run)
- [x] T027 `npm run check`, `npm run lint` (Prettier only on changed files), the whole e2e suite (`E2E_BROWSER_CHANNEL=chrome`)
- [x] T028 Look at every replaced place in the browser at 1280 px and 390 px; fix what looks wrong
- [x] T029 Compare with branch `claude/goofy-davinci-5f203b` (`no-fill.ts` identical, `Input` merge, `e2e/no-fill.spec.ts` still green after a trial merge); `CLAUDE.md` key files; `specs/README.md` status

## Dependencies & Execution Order

- Phase 1 → Phase 2 → Phases 3–5 → Phase 6.
- Phase 3 builds `DateCalendar`, `ParsedField` and `PickerSurface`, which Phases 4 and 5 reuse; Phase 4 and Phase 5 are independent of each other.
- Inside a phase: tests first, then components, then the places that use them.

## Parallel Example: Phase 3

```text
Task: "T007 typing tests in e2e/date-inputs.spec.ts"   (one file: write T007–T009 together)
Task: "T014 contract valid-from in WorkContractsPanel and settings/users"  (after T012)
```

## Implementation Strategy

1. MVP: Phases 1–3 (the date field everywhere a single date is entered).
2. Then the time field (Phase 4) and the period (Phase 5); each leaves the suite green.
3. Phase 6 closes the feature: nothing native left, specs adjusted, checked at both widths.
