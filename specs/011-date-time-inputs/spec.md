# Feature Specification: Own date and time inputs — date, time, date and time, date range

**Feature Branch**: `011-date-time-inputs` (work happens on `main`; the name labels the folder)

**Created**: 2026-12-06

**Status**: Built 2026-12-06 (see [tasks.md](tasks.md)) — clarifications decided by the implementer (see _Clarifications_)

**Input**: The browsers' date and time fields are often only half good. An own,
reusable picker for every input in the app: date, time, date with time and a
period (from–to, optionally half days at the start and the end). Research first
what is fastest and clearest per device: desktop with keyboard, touch and phone,
spans and periods.

## Context

What exists today:

- Every date and time in a form is the browser's own field: 13 fields in 10
  places (entry dialog: date, start, end; timer dialog: date, time; move entry
  to a date; time clock widget: correct the end time; attendance: edit clock
  in and out; work contracts in the profile and in the member settings: valid
  from; special days: from, to; screenshot cleanup: from, to; report export:
  from, to). No date-and-time field and no period field exist; periods are two
  separate date fields.
- What the field looks like and how it is typed depends on the browser and its
  language, not on the app's language: an English browser shows a German user
  month/day/year and a 12-hour clock, and each browser opens a different
  picker (or none). The fields know nothing about the app: no "today" or
  "yesterday", no weekday, no week that starts on Monday in every browser.
- The leave planner (010, phase 3) needs a period with an optional half day at
  the start and at the end. The browser has no such field.

Values are calendar days (year-month-day) and times of day (hours:minutes).
They stay exactly as they are; this feature changes how they are entered, not
what is stored.

The research behind the choices below is in [research.md](research.md).

## User Scenarios & Testing _(mandatory)_

### User Story 1 - Type a date fast on the desktop (Priority: P1)

A user books yesterday's work in the entry dialog. In the date field they type
`19.11` and press Tab; the field shows `19.11.2026` with the weekday, and the
entry is booked on that day. Instead of digits they can type `gestern`,
`heute`, `morgen`, a weekday (`Mo`) or `-2`. Arrow up and down move the date by
a day. Anything the field cannot read is pointed out next to the field and is
not taken as a date.

**Why this priority**: The date field is in every booking and every
correction; typing is the fastest way for a keyboard user.

**Independent Test**: In the entry dialog type `19.11` + Tab, `gestern` + Tab,
`31.02.` + Tab: the first two show the full date and save on that day, the
third shows an error and saving is refused as with an empty date.

**Acceptance Scenarios**:

1. **Given** today is 06.12.2026, **When** the user types `19.11` and leaves
   the field, **Then** it shows `19.11.2026` and the weekday `Do`.
2. **Given** an empty date field, **When** the user types `gestern` (English:
   `yesterday`), **Then** it shows yesterday's date.
3. **Given** a date, **When** the user presses Arrow up, **Then** the date is
   one day later; Arrow down one day earlier.
4. **Given** the user types `31.02.2026`, **When** they leave the field,
   **Then** the field is marked invalid, says it cannot read the date, and
   holds no date.
5. **Given** a field with an earliest date of 01.01.2026, **When** the user
   types `24.12.2025`, **Then** the field says the earliest allowed date.

---

### User Story 2 - Pick a date in a calendar, with mouse or keyboard (Priority: P1)

Next to every date field is a calendar button. It opens a month with the
current value (or today) selected, Monday first, today marked, the days before
the earliest and after the latest allowed date unavailable. Clicking a day, or
moving with the arrow keys and pressing Enter, sets the date and closes the
calendar; Escape closes it without a change and puts the focus back on the
button.

**Why this priority**: A calendar shows the weekday and the week, which
matters for dates near today (last Friday, the Monday after the holiday).

**Independent Test**: Open the calendar of the move-entry dialog, press
Page down (next month), Arrow right twice, Enter: the field shows that date and
the focus is on the calendar button.

**Acceptance Scenarios**:

1. **Given** a date field with 19.11.2026, **When** the calendar opens, **Then**
   November 2026 is shown with the 19th selected and focused, weeks start on
   Monday.
2. **Given** the open calendar, **When** the user presses Arrow keys, Page up /
   Page down, Shift + Page up / Page down, Home / End, **Then** the focus moves
   by a day, a week, a month, a year, to the start / end of the week.
3. **Given** the open calendar, **When** Escape is pressed, **Then** it closes,
   the value is unchanged and the focus returns to the calendar button.
4. **Given** a latest date of today, **When** the calendar shows the next
   month, **Then** its days cannot be chosen.

---

### User Story 3 - Type and pick a time (Priority: P1)

In the entry dialog the user types `830` for the start and `17` for the end;
the fields show `08:30` and `17:00`. `jetzt` (English: `now`) takes the current
time. Arrow up and down move the time in steps of 15 minutes, with Shift by
one minute. A clock button opens a choice of the hour and then the minute in
steps of five; two clicks set the time.

**Why this priority**: Start and end are typed in every booking and every
correction of the time clock.

**Independent Test**: Type `830`, `8:5`, `1745`, `25:00` into the start field:
`08:30`, `08:05`, `17:45`, then an error. Open the clock, choose 9 and 45: the
field shows `09:45`.

**Acceptance Scenarios**:

1. **Given** an empty time field, **When** the user types `8` and leaves the
   field, **Then** it shows `08:00`.
2. **Given** `08:07`, **When** Arrow up is pressed, **Then** it shows `08:15`;
   with Shift + Arrow up `08:08`.
3. **Given** the clock choice is open, **When** the user chooses hour 9 and
   minute 45, **Then** the field shows `09:45` and the choice closes.
4. **Given** the user types `25:00`, **When** they leave the field, **Then** it
   is marked invalid and holds no time.

---

### User Story 4 - Dates and times on a phone (Priority: P1)

On a phone a tap on the calendar button opens a sheet from the bottom with a
month whose days are large enough to hit with a thumb; a tap on a day sets it
and closes the sheet. "Heute" is one tap away. The time opens a sheet with the
hours and then the minutes as large buttons; two taps set the time. The field
itself can still be typed into with the phone's number keys.

**Why this priority**: People book and correct times on the phone;
the browsers' phone pickers differ and are slow for times (wheels).

**Independent Test**: At phone width open the start date of the timer dialog,
tap a day: the sheet closes and the date is set; open the time, tap 7 and 30:
`07:30`.

**Acceptance Scenarios**:

1. **Given** phone width, **When** the calendar button of a date field is
   tapped, **Then** a sheet with one month opens from the bottom, days at
   least 44 pixels high.
2. **Given** the open sheet, **When** a day is tapped, **Then** the sheet closes
   and the field shows that date.
3. **Given** phone width, **When** the time field is focused, **Then** the
   phone offers its number keys.

---

### User Story 5 - Choose a period, with half days (Priority: P2)

For the report export, the screenshot cleanup, a special day or a leave
request the user chooses a period. They type both dates or open one calendar
in which the first click is the start and the second the end; the days in
between are highlighted, on the desktop two months are visible. The number of
days is shown. Where half days are allowed (leave), the first and the last day
can each be marked as half a day; for a single day there is one "half day"
choice.

**Why this priority**: The leave dialog of 010 needs it; the other periods
work today with two date fields and only gain comfort.

**Independent Test**: In the report export open the period calendar, click
the 3rd and the 7th: from 03., to 07., "5 Tage". In a period with half days,
mark the first day half: the value carries the half start.

**Acceptance Scenarios**:

1. **Given** an empty period, **When** the user clicks the 3rd and then the 7th,
   **Then** the period is 3rd–7th and the calendar closes.
2. **Given** a period 3rd–7th, **When** the user types a start of the 10th,
   **Then** the end moves to the 10th (the end is never before the start).
3. **Given** a period with half days allowed and start = end, **When** the user
   looks at the half-day choices, **Then** there is one "Halber Tag" choice.
4. **Given** a period whose end is disabled (a yearly special day), **When**
   the user opens the calendar, **Then** a single day is chosen.

---

### User Story 6 - Every date and time field in the app is the new one (Priority: P1)

All 13 fields listed under Context use the new fields. Each place keeps its
label, its rules (earliest date, disabled) and what it saves.

**Why this priority**: One way to enter a date across the app is the point of
the feature; a mix of old and new fields is worse than either.

**Independent Test**: Search the app for the browser's own date and time
fields: none. The existing browser tests of the entry dialog, timer, calendar,
attendance and leave pass with values typed as today.

**Acceptance Scenarios**:

1. **Given** any form with a date or time, **When** it is opened in any
   supported browser and language, **Then** the date reads day.month.year in
   German and the time is 24-hour.
2. **Given** a browser test that types `2026-11-19` into a date field, **When**
   it saves, **Then** the value saved is 19 November 2026.

### Edge Cases

- A date without a year (`24.12`) takes the current year; a two-digit year
  (`24.12.26`) the year nearest to today in that century window (`98` → 1998).
- A day alone (`19`) is that day of the current month; a weekday (`Mo`,
  `Montag`, English `mon`) is that day of the current week (Monday to Sunday).
- `+3` / `-3` are days from today; the ISO form `2026-11-19` is always read
  (paste, tests).
- Days that do not exist (31.02., 29.02. in a non-leap year) are errors, never
  rolled over into the next month.
- An empty field holds no value; a required field says so when the form is
  saved, as today.
- A time of 24:00 or more, or minutes of 60 or more, is an error.
- English: the date follows the app's English date format (as in the lists),
  the time stays 24-hour, the week still starts on Monday.
- A disabled field cannot be typed into and its button does not open.
- The value set by the program (a quick choice in the timer dialog, an entry
  opened for editing) shows in the field at once, also while the calendar is
  open.
- A period whose start is typed after its end moves the end to the start; an
  end typed before the start is an error.
- The phone layout is chosen by screen width; a tablet in landscape gets the
  desktop popover with touch-sized days.

## Requirements _(mandatory)_

### Functional Requirements

- **FR-001**: The app MUST offer four input types — date, time, date with time,
  period of dates (optionally with half days at start and end) — and use them
  for every date and time a user enters.
- **FR-002**: Every field MUST keep the value format the app stores today
  (calendar day as year-month-day, time as hours:minutes) so that the places
  that use them stay unchanged; an empty or unreadable field holds no value.
- **FR-003**: A date field MUST accept typed dates in the app language's order
  with or without year and separators, two-digit years, the ISO form, the words
  for today, yesterday, tomorrow, the day before yesterday and the day after
  tomorrow, weekday names and abbreviations, and `+N` / `-N` days; it MUST show
  the date in the app's format with its weekday once the field is left.
- **FR-004**: A time field MUST accept `H`, `HH`, `HMM`, `HHMM`, `H:MM` (also
  with `.` or `h`) and the word for now, and show `HH:MM` (24-hour) once the
  field is left.
- **FR-005**: Arrow keys MUST change a focused date by a day, a time by a
  15-minute step (with Shift one minute), and Alt + Arrow down MUST open the
  picker.
- **FR-006**: Every date field MUST have a button that opens a month calendar
  (weeks from Monday, today marked, value selected, out-of-range days not
  choosable) operable as the WAI-ARIA date picker dialog: arrows, Page up/down,
  Shift + Page up/down, Home/End, Enter/Space, Escape with focus back on the
  button.
- **FR-007**: Every time field MUST have a button that opens a choice of hour
  and then minute (five-minute steps) and "Jetzt".
- **FR-008**: On phone width the calendar and the time choice MUST open as a
  sheet from the bottom with targets of at least 44 × 44 pixels; a tap on a day
  or on a minute sets the value and closes the sheet.
- **FR-009**: A period MUST be choosable in one calendar (first choice start,
  second end, range highlighted, two months on the desktop) and by typing both
  dates; the end MUST never be before the start; the number of calendar days
  MUST be shown; the end MAY be disabled, which makes it a single day.
- **FR-010**: Where enabled, a period MUST offer "first day half" and "last day
  half", or one "half day" when start and end are the same day.
- **FR-011**: Fields MUST support an earliest and a latest allowed value,
  disabled, a label that names them, and the app's languages (German, English)
  including the words they read; errors and the format hint MUST be announced
  to screen readers with the field.
- **FR-012**: Every field MUST keep password managers and browser autofill out
  (the same rule as every other field of the app).
- **FR-013**: The browser tests MUST still be able to type a value into a field
  (including the ISO form) and read the value shown.

### Key Entities

- **Calendar day**: year, month, day; no time zone, read in the local calendar.
- **Time of day**: hours 0–23 and minutes 0–59.
- **Period**: first and last calendar day (inclusive), optionally a half first
  day and a half last day.

## Success Criteria _(mandatory)_

### Measurable Outcomes

- **SC-001**: A date in the current year is entered with the keyboard in at
  most six keystrokes (`19.11` + Tab), yesterday in at most eight (`gestern` +
  Tab), a time in at most five (`830` + Tab).
- **SC-002**: On a phone a date in the shown month takes two taps (open, day),
  a time three (open, hour, minute).
- **SC-003**: No browser date, time or date-time field remains in the app.
- **SC-004**: Every date and time shown in a field follows the app's language,
  in every browser and browser language.
- **SC-005**: Every function of the fields works with the keyboard alone; the
  calendar follows the WAI-ARIA date picker dialog's keyboard map.
- **SC-006**: All existing browser tests pass, adjusted only where they read
  the displayed value; new browser tests cover typing, the calendar, the time
  choice, the period and the phone sheet.

## Clarifications

### Session 2026-12-06

Open questions, decided by the implementer so that the work is not
blocked; each can be changed in one place:

- Q1: `24.12` without a year — which year? → A (default): the current year.
  Alternative: the year that puts the date nearest to today (helps in early
  January for last December, surprises when planning leave for next January).
- Q2: Steps for the time — Arrow keys and the minute choice? → A (default):
  Arrow keys 15 minutes (Shift one minute), minute choice in five-minute
  steps. Alternative: 5 minutes for both.
- Q3: On the phone — does a tap into a date field open the keyboard or the
  calendar sheet? → A (default): the keyboard (number keys for times); the
  sheet opens from the button next to the field. Alternative: the field
  opens the sheet, typing only after a "type instead" switch in the sheet.

### Decided by the implementer

- The English date order follows the app's English date format as it appears
  in lists today; times are 24-hour in both languages.
- A weekday name means that day of the current week (Monday to Sunday), not
  the next one, because most dates in the app are booked after the fact.
- A typed date outside the allowed range keeps the date and shows the error;
  the place that saves decides, as with the browser's own field today.

## Assumptions

- The values the app stores and the server checks stay as they are; no
  migration, no API change.
- Week numbers are not shown in the calendar (not asked for, can follow).
- Times of day have minute precision; seconds are not entered anywhere.
- Ranges of times within one day (start–end of an entry) stay two time fields
  with the computed duration, as today in the entry dialog.
- The date-with-time field is a date field and a time field side by side with
  one label, as the timer and entry dialogs show them today.
