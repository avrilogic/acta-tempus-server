# Contract: date and time components

`import { DateInput, TimeInput, DateTimeInput, DateRangeInput } from '$lib/components/datetime';`

Values are the strings the app stores today. `''` is "no value" (empty or
unreadable field), as with the browser's own fields.

| Value        | Format       | Example      |
| ------------ | ------------ | ------------ |
| Calendar day | `YYYY-MM-DD` | `2026-11-19` |
| Time of day  | `HH:MM`      | `08:30`      |

## DateInput

| Prop          | Type                         | Default     | Meaning                                                                |
| ------------- | ---------------------------- | ----------- | ---------------------------------------------------------------------- |
| `value`       | `string` (bindable)          | `''`        | `YYYY-MM-DD` or `''`                                                   |
| `id`          | `string`                     | generated   | id of the text field, for `<Label for>` and tests                      |
| `min`, `max`  | `string`                     | none        | earliest / latest day (`YYYY-MM-DD`), inclusive                        |
| `disabled`    | `boolean`                    | `false`     | no typing, button does not open                                        |
| `required`    | `boolean`                    | `false`     | hides "Leeren" in the picker; the form's own check stays the authority |
| `name`        | `string`                     | none        | adds a hidden input with the value, for form actions                   |
| `label`       | `string`                     | none        | accessible name when there is no `<Label for={id}>` (`aria-label`)     |
| `placeholder` | `string`                     | format hint | `TT.MM.JJJJ` / `MM/DD/YYYY`                                            |
| `class`       | `string`                     | none        | on the wrapper                                                         |
| `onchange`    | `(value: string) => void`    | none        | after a committed change (typing, picker, keys)                        |
| `onkeydown`   | `(e: KeyboardEvent) => void` | none        | runs after the field has committed (Enter submits with the new value)  |
| `invalid`     | `boolean`                    | `false`     | marks the field invalid from outside (server error)                    |

## TimeInput

Same as `DateInput` for `value` (`HH:MM`), `id`, `min`, `max` (`HH:MM`),
`disabled`, `name`, `label`, `placeholder` (`hh:mm`), `class`, `onchange`,
`onkeydown`, `invalid` (a time field has no "Leeren", so no `required`), plus:

| Prop         | Type     | Default | Meaning                                                |
| ------------ | -------- | ------- | ------------------------------------------------------ |
| `step`       | `number` | `15`    | minutes for Arrow up/down (Shift: 1, Page up/down: 60) |
| `minuteStep` | `number` | `5`     | minutes between the buttons of the minute choice       |
| `inputClass` | `string` | none    | on the text field itself (e.g. `font-mono`)            |

## DateTimeInput

| Prop                           | Type                      | Default            | Meaning                                      |
| ------------------------------ | ------------------------- | ------------------ | -------------------------------------------- |
| `date`                         | `string` (bindable)       | `''`               | `YYYY-MM-DD`                                 |
| `time`                         | `string` (bindable)       | `''`               | `HH:MM`                                      |
| `id`                           | `string`                  | generated          | id of the date field (the label points here) |
| `timeId`                       | `string`                  | `${id}-time`       | id of the time field                         |
| `dateLabel`, `timeLabel`       | `string`                  | "Datum", "Uhrzeit" | accessible names of the two fields           |
| `labelledby`                   | `string`                  | none               | id of the visible label that names the group |
| `groupLabel`                   | `string`                  | none               | name of the group when no label is visible   |
| `min`, `max`                   | `string`                  | none               | for the date                                 |
| `disabled`, `required`         | `boolean`                 | `false`            | both fields / no "Leeren" for the date       |
| `ondatechange`, `ontimechange` | `(value: string) => void` | none               | after a committed change                     |

## DateRangeInput

| Prop                   | Type                 | Default      | Meaning                                                                             |
| ---------------------- | -------------------- | ------------ | ----------------------------------------------------------------------------------- |
| `from`, `to`           | `string` (bindable)  | `''`         | `YYYY-MM-DD`, inclusive; `to` never before `from`                                   |
| `halfStart`, `halfEnd` | `boolean` (bindable) | `false`      | only with `halfDays`; a single day uses `halfStart` alone (`halfEnd` stays `false`) |
| `halfDays`             | `boolean`            | `false`      | shows the half-day choices                                                          |
| `fromId`, `toId`       | `string`             | generated    | ids of the two fields                                                               |
| `fromLabel`, `toLabel` | `string`             | "Von", "Bis" | visible labels                                                                      |
| `min`, `max`           | `string`             | none         | for both ends                                                                       |
| `disabled`             | `boolean`            | `false`      | everything                                                                          |
| `toDisabled`           | `boolean`            | `false`      | end field disabled, the calendar picks a single day                                 |
| `showDays`             | `boolean`            | `true`       | "5 Tage" (calendar days) under the fields                                           |
| `inline`               | `boolean`            | `false`      | the two fields become items of the parent's grid (`display: contents`)              |
| `summary`              | `Snippet`            | none         | replaces the day count (e.g. working days from `leave.preview`)                     |
| `onchange`             | `(range) => void`    | none         | after a committed change: `{ from, to, halfStart, halfEnd }`                        |

## Keyboard

| Where             | Keys                                                                                                                                         |
| ----------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| Date field        | type; Enter / Tab commit; ↑ ↓ ± 1 day; Page ↑ ↓ ± 1 month; Alt + ↓ open the calendar                                                         |
| Time field        | type; Enter / Tab commit; ↑ ↓ next / previous quarter hour; Shift + ↑ ↓ ± 1 min; Page ↑ ↓ ± 1 h; Alt + ↓ open                                |
| Calendar (dialog) | ← → ± 1 day; ↑ ↓ ± 1 week; Page ↑ ↓ ± 1 month; Shift + Page ↑ ↓ ± 1 year; Home / End start / end of week; Enter / Space choose; Escape close |
| Time choice       | arrows move; Enter / Space choose; Escape close                                                                                              |

## Period: which end a click sets

| Opened from  | First click                                     | Second click                              |
| ------------ | ----------------------------------------------- | ----------------------------------------- |
| "Von"        | start (an end before it is cleared), stays open | end (closes); before the start: new start |
| "Bis"        | end (closes); before the start: new start       | —                                         |
| `toDisabled` | the single day (closes)                         | —                                         |

The popover stays at the field that opened it; while the end is chosen, the
day under the pointer previews the period.

## Try them

`/dev/inputs` (dev server only) shows every field with its bound values.
