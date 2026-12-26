# Implementation Plan: Own date and time inputs — date, time, date and time, date range

**Branch**: `011-date-time-inputs` (on `main`) | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md)

## Summary

Four Svelte components replace the browser's date and time fields: a **text
field with a tolerant parser** is the primary input on every device (typing is
the fastest path for known dates and for times, [research](research.md) R1, R2),
a **button next to it** opens a month calendar (desktop: popover; phone: bottom
sheet with 44-pixel days) or a two-step hour/minute choice. The calendar is the
bits-ui `Calendar` that the shadcn calendar already wraps, extended by the
WAI-ARIA keys it lacks (Page up/down, Shift + Page up/down, Home/End) and
German labels; a period is drawn over the same calendar. Parsing and formatting are a pure module, tested
without a browser. Values stay `YYYY-MM-DD` and `HH:MM`, so the 13 places that
use the browser fields today change one tag each.

## Technical Context

SvelteKit 2, Svelte 5 runes, shadcn-svelte on bits-ui 2.18 (`Calendar`,
`Popover`), vaul-svelte (`Drawer`), `@internationalized/date`
(already a dependency of the calendar). **No new dependency, no migration, no
API change.** Tests: Playwright; the parser in a spec file without a browser
(`e2e/date-input-rules.spec.ts`, like `leave-rules.spec.ts`), the components in
the browser at desktop and phone width (`e2e/date-inputs.spec.ts`).

bits-ui's own `DateField` / `DatePicker` / `TimeField` were checked and not
taken as the typing surface: their segments (spin buttons per day, month,
year) do not read `19.11`, `gestern` or a pasted ISO date, Playwright cannot
`.fill()` them, and screen readers announce each segment on its own (research
R1, R4). Their calendar grid is taken; `RangeCalendar` is not, because it
always restarts with the start, so changing only the end of a period would
take two clicks (D9).

## Constitution Check

| Principle                | Touched | How it holds                                                                                                                                                                                                                                                   |
| ------------------------ | ------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| I. Stateless replicas    | no      | Client components only.                                                                                                                                                                                                                                        |
| II. Access on the server | no      | No procedure changes; the server keeps validating every date and time it receives.                                                                                                                                                                             |
| III. Bookings never lost | yes     | The entry, timer and move dialogs keep their values and checks; an unreadable date or time empties the value (as the browser field does) so the dialog's own "required" check refuses the save instead of saving a wrong day.                                  |
| IV. Time is unambiguous  | yes     | Values stay calendar-day keys and wall-clock `HH:MM`; day arithmetic runs on keys in UTC (`src/lib/leave/dates.ts`), so summer time cannot shift a day. "Today" is the browser's local day, as it is for the browser field today.                              |
| V. Tests drive the flows | yes     | Parser rules without a browser; browser tests for typing, calendar keyboard, time choice, period with half days, phone sheet; existing specs keep `.fill()` and read the displayed value.                                                                      |
| VI. German UI            | yes     | Labels, hints, errors and calendar labels through `i18n` (`dateInput.*`); words the parser reads (`heute`, `today`, weekdays) in both languages. Built from shadcn-svelte parts (`Input`, `Popover`, `Drawer`, `Button`, `Checkbox`, the calendar primitives). |

## Decisions

- **D1 A text field is the input, the picker is help.** Each field is the
  shadcn `Input` (`type="text"`), not segments. Typing is committed on blur and
  Enter: the text is parsed, the bound value set, the text rewritten in the
  app's format (`19.11.2026`, `08:30`). Complete forms (`2026-11-19`,
  `19.11.2026`, `08:30`) and an emptied field are taken on every keystroke, so
  Playwright's `.fill()` and the browser's paste set the value without a blur.
  An unreadable text sets the value to `''`, keeps the text and shows the
  error (`aria-invalid`, message linked by `aria-describedby`).
- **D2 Parser** (`src/lib/datetime-input/parse.ts`, pure, relative imports,
  reads both languages' words regardless of the UI language):
  - Date: ISO `YYYY-MM-DD`; numbers in the locale's order (`de` d.m.y, `en`
    m/d/y — from `Intl.DateTimeFormat#formatToParts`, so the field reads what it
    shows) with any of `. / - , space` as separator, one part = day of the
    current month, two = day and month of the current year (spec Q1), three
    with a two- or four-digit year; digits alone: 1–2 day, 3 `D MM`, 4 `DD MM`,
    6 `DD MM YY`, 8 `DD MM YYYY`; two-digit years in the 100-year window
    around today (−50 … +49); `heute/today`, `morgen/tomorrow`,
    `gestern/yesterday`, `übermorgen`, `vorgestern`; weekday names and
    prefixes of at least two letters (`mo`, `di`, `do`, `fr`, `tue`, `thu`) =
    that day of the current Monday–Sunday week; `+N` / `-N` days from today.
    Days that do not exist are errors (no rollover); years outside 1900–2199
    are errors.
  - Time: `H`, `HH` (full hour), `HMM`, `HHMM`, `H:M`/`H:MM` with `:`, `.`,
    `h` or space, an optional `uhr`/`h` suffix, `am`/`pm` (English habit),
    `jetzt/now`. 0–23 h, 0–59 min; `24:00` is an error.
- **D3 Keys in the field.** Date: Arrow up/down ± 1 day, Page up/down ± 1
  month (day clamped to the month), an empty field starts at today; stepping
  stops at `min`/`max`. Time: Arrow up/down to the next/previous quarter hour
  (`08:07` ↑ `08:15`), Shift + Arrow ± 1 minute, Page up/down ± 1 hour,
  wrapping at midnight like the browser field (spec Q2). Alt + Arrow down opens
  the picker (`aria-keyshortcuts`). The hint (format + keys) is a visually
  hidden description of the field; the placeholder shows the format
  (`TT.MM.JJJJ`, `hh:mm`).
- **D4 Weekday in the field, echo while typing.** A date field shows the short
  weekday (`Do`) at its right edge, hidden from screen readers (the button
  names the full date). While the typed text differs from the shown value, an
  `<output>` under the field echoes what it will become (`→ Mi., 18.11.2026`;
  research R1, Roselli); it is linked to the field and disappears once the
  text is committed.
- **D5 Calendar** (`DateCalendar.svelte`): bits-ui `Calendar.Root` built from
  the shadcn calendar parts, `locale` from
  `i18n`, `weekStartsOn={1}`, `fixedWeeks`, `minValue`/`maxValue` from
  `min`/`max`, `initialFocus` (focus on the selected day, else today),
  `preventDeselect`, month and year as selects in the caption (years from
  `min`/`max`, else ±10 around the value). A keydown handler adds what bits-ui
  leaves out of the WAI-ARIA dialog: Page up/down (month), Shift + Page up/down
  (year), Home/End (Monday/Sunday of the week); it moves the placeholder month
  and focuses the day after the render. Previous/next month buttons get German
  labels through the `child` snippet (bits-ui hard-codes "Previous"/"Next").
  Today is marked with `aria-current="date"` and bold; the day's label is the
  full date in the app language (bits-ui). A period is drawn over the grid
  (start, end, the days between) for the days of each shown month; with two
  months the neighbour month's days are hidden, they are shown next to it.
- **D6 Surface: popover on the desktop, sheet on the phone**
  (`PickerSurface.svelte`). `IsMobile` (width < 768 px) picks a vaul `Drawer`
  from the bottom with a title, the calendar at `--cell-size: 2.75rem` (44 px)
  and footer buttons (a visible close button, research R2); otherwise the
  shadcn `Popover`, `align="start"`, role dialog with the field's label.
  Choosing a day or a minute closes the surface; Escape and the trigger close
  it, the focus returns to the button that opened it. Quick choices in the
  date surface: "Gestern", "Heute" (the words a number pad cannot type) and
  "Leeren" when the field is not required.
- **D7 Time choice** (`TimePickerPanel.svelte`): first 24 hour buttons (6 × 4),
  then 12 minute buttons in five-minute steps (4 × 3) and a way back to the
  hours; "Jetzt" on top. Roving focus with the arrow keys inside each grid,
  `aria-pressed` on the current hour/minute. Two choices set the time and
  close. No wheels, no dial: both are slower than typing or a grid of
  buttons for a time to the minute (research R2).
- **D8 Phone keyboard.** Times use `inputmode="numeric"` (`0830` → `08:30`);
  dates use `inputmode="decimal"`, which gives digits and a separator on
  iOS and Android (`19,11` is read like `19.11`); the words stay available on
  the full keyboard of the desktop. A tap into the field types, the button
  opens the sheet (spec Q3).
- **D9 Period** (`DateRangeInput.svelte`): two date fields (own ids and labels,
  default "Von"/"Bis"), each with a calendar button that opens the same
  calendar (two months on the desktop, one on the phone), anchored at that
  field. The button decides which end a click sets: from "Von" the first click
  is the start and the calendar stays open for the end, from "Bis" a click
  sets the end; a click before the start makes a new start. While the end is
  chosen the day under the pointer previews the period (research R3, Carbon,
  USWDS). `inline` makes the two fields items of the parent's grid (special
  days).
  The end is never before the start: a start typed after the end moves the
  end; an end typed before the start is an error. `toDisabled` makes it a
  single day (yearly special day). The number of calendar days ("5 Tage") is
  shown unless the caller passes its own `summary` snippet (the leave dialog
  shows working days from `leave.preview`). With `halfDays`: checkboxes
  "Erster Tag halb" / "Letzter Tag halb" bound to `halfStart` / `halfEnd`;
  for a single day one "Halber Tag" bound to `halfStart` and `halfEnd` forced
  to `false` (the 010 model of a half single day).
- **D10 Date with time** (`DateTimeInput.svelte`): a date field and a time field
  side by side in a `role="group"` named by the label, `bind:date` and
  `bind:time` (the timer and entry dialogs keep their two strings and
  `fromInputs()`).
- **D11 Password managers.** Every text field spreads `noFill()` from
  `src/lib/no-fill.ts`, the helper of branch `claude/goofy-davinci-5f203b`,
  copied byte for byte so the two branches merge cleanly; once that branch is
  merged the shared `Input` sets the same attributes again, which is harmless.
- **D12 Placement.** Components in `src/lib/components/datetime/` with an
  `index.ts`; the pure module in `src/lib/datetime-input/` (`parse.ts`,
  `format.ts`, `step.ts`) reuses `src/lib/leave/dates.ts` for day keys. The
  typing part is one `ParsedField.svelte` for dates and times (parse, format,
  step and messages as props); `DateField.svelte` configures it for dates.
  `/dev/inputs` shows every field on the dev server (404 in a build) for
  trying them out and for the tests of what no page uses yet (half days,
  min/max).
- **D13 Tests.** `.fill('2026-11-19')` keeps working (D1); assertions on the
  shown value change from `2026-11-19` to `19.11.2026`. New: parser rules
  (no browser), browser flows at 1280 × 800 and 390 × 844.

## Project Structure

```text
src/lib/datetime-input/parse.ts            # D2 date and time grammar (pure)
src/lib/datetime-input/format.ts           # display format, order, hint, weekday (pure)
src/lib/datetime-input/step.ts             # D3 key steps, clamping (pure)
src/lib/no-fill.ts                         # D11, identical to the password-manager branch
src/lib/components/datetime/DateInput.svelte
src/lib/components/datetime/TimeInput.svelte
src/lib/components/datetime/DateTimeInput.svelte
src/lib/components/datetime/DateRangeInput.svelte
src/lib/components/datetime/ParsedField.svelte          # D1–D4, shared by date and time
src/lib/components/datetime/DateField.svelte            # ParsedField with the date grammar
src/lib/components/datetime/DateCalendar.svelte         # D5 (also draws a period)
src/lib/components/datetime/calendar-keys.ts            # D5 the WAI-ARIA keys bits-ui lacks
src/lib/components/datetime/TimePickerPanel.svelte      # D7
src/lib/components/datetime/PickerSurface.svelte        # D6
src/lib/components/datetime/index.ts
src/routes/dev/inputs/                     # D12 every field, dev server only
src/lib/i18n/messages/{de,en}.ts           # dateInput.*
# the 13 fields:
src/lib/components/SaveEntryModal.svelte   # date + start (DateTimeInput), end (TimeInput)
src/lib/components/TimerDialog.svelte      # DateTimeInput
src/lib/components/entries/MoveEntryDialog.svelte
src/lib/components/StempeluhrWidget.svelte # resolve time
src/lib/components/WorkContractsPanel.svelte
src/lib/components/leave/SpecialDaysPanel.svelte  # DateRangeInput, to disabled when yearly
src/lib/components/files/ScreenshotsGallery.svelte # DateRangeInput
src/routes/attendance/+page.svelte         # clock in / out
src/routes/reports/+page.svelte            # export period
src/routes/settings/users/+page.svelte     # contract valid from
e2e/date-input-rules.spec.ts, e2e/date-inputs.spec.ts, existing specs adjusted
```

## Interface

The component props are the contract for the places that use them and for the
leave dialog of 010: [contracts/components.md](contracts/components.md).

## Delivery

1. Pure module and its rules test (D2, D3, format).
2. `DateInput` with calendar and surface (US1, US2, US4 date) — move-entry
   dialog first, then every single date field.
3. `TimeInput` with the time choice (US3, US4 time) — every time field;
   `DateTimeInput` in the timer and entry dialogs.
4. `DateRangeInput` (US5) — export, screenshots, special days; ready for the
   leave dialog.
5. Adjust existing specs, new browser specs, check desktop and phone width.

## Coverage

| Requirement    | Implementation       | Test                                                       |
| -------------- | -------------------- | ---------------------------------------------------------- |
| FR-001         | four components, D12 | grep: no browser date, time or datetime field in `src/`    |
| FR-002, FR-013 | D1                   | existing specs with `.fill()`; date-inputs: ISO fill       |
| FR-003, FR-004 | D2, D4               | date-input-rules; date-inputs: typing                      |
| FR-005         | D3                   | date-input-rules (step); date-inputs: arrows               |
| FR-006         | D5, D6               | date-inputs: calendar keyboard, Escape and focus           |
| FR-007         | D7                   | date-inputs: time choice                                   |
| FR-008         | D6, D8               | date-inputs at 390 × 844: sheet, day size, tap closes      |
| FR-009, FR-010 | D9                   | date-inputs: period by clicks, typed start moves end, half |
| FR-011         | D1, D3, D5, i18n     | date-inputs: min, disabled, labels, English                |
| FR-012         | D11                  | date-inputs: attributes on every field                     |
