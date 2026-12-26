# Research: date and time input per device

**Feature**: [spec.md](spec.md) · **Date**: 2026-12-06

Findings from the pages listed under _Sources_ (read on 2026-12-06), then the
decisions they lead to. Quotes are paraphrased. Not readable: most of Baymard's
date-picker guideline (paywall), the full NordiCHI 2018 time-picker paper
(abstract only). No Sara Soueidan article on date pickers was found; Hassell
Inclusion, DigitalA11Y, USWDS and MOJ cover that ground.

## R1 Desktop with keyboard: segments, a tolerant text field, or a calendar?

- **A calendar wins for dates near today.** NN/g: calendar pickers suit dates
  close to the present, typing is faster for distant ones; always allow typing,
  mark today, never make users type separators [1]. The U.S. Census Bureau
  (2026, n = 1000, near dates only) found a calendar faster than three
  dropdowns on all six tasks and faster than a masked text field on five, and
  more accurate for "a week from today" and "two Mondays ago"; satisfaction
  did not differ; on a repeated task typing caught up [32]. GOV.UK: a calendar
  only for near dates or when the weekday matters, never alone without a text
  input [16]; USWDS and Carbon say the same [18, 21].
- **Typing wins for known and distant dates, if the parser is forgiving.**
  Smashing: accept dates with or without separators, hyphens or slashes, short
  or long years, at most about eight keystrokes; natural words ("yesterday")
  and shortcuts ("today", "in 7 days") only if made visible [22]. Material 3:
  no input masks while typing (they change what screen-reader users typed),
  format on Enter or blur, accept dashes, spaces, slashes, dots and missing
  leading zeros [8]. Fastmail's production widget reads numeric dates, ISO,
  month names, "last wed", and times like `1930`, `7p`, `11` [31]. Roselli:
  for known dates a plain text field that accepts many formats and echoes the
  parsed date in an `<output>` [24].
- **Segments** (spin buttons per part, as in `type=date`, React Aria, Bits UI
  `DateField`) take the order from the locale and bring up number keys [28,
  30], but Dragon could not dictate into native segments, WebKit announced
  segments only as "group" until 2023 and did not read the value until 2024
  [25, 45, 46], and Playwright's `fill()` works only on inputs, textareas and
  contenteditable [49].
- **Hints and errors.** Put the format in a hint, not only the placeholder;
  flag only what is wrong [21, 26]. Example dates should make the order clear
  [16]. Specific messages in order: missing, impossible ("must be a real
  date"), then the rule that is broken, naming it [15]. Do not guess clearly
  invalid input, explain and suggest [1]. Error below the field, linked by
  `aria-describedby` [9, 13].

## R2 Touch and phone

- **Material 3** dates: docked (field with dropdown calendar) on larger
  screens, modal calendar or modal input on phones, a toggle between calendar
  and typing; not the modal calendar for distant dates [7]. Times: wheel,
  input or dial; every time picker must switch to text input; the dial is
  modal only; a button group or menu when only preset times are valid [9, 10].
  Android's own default for 24-hour clocks is text input, the dial for 12-hour
  [11].
- **Apple HIG**: compact (a button opening a modal calendar), inline, wheels;
  pickers near their field; coarser minute steps (e.g. 15) on wheels [12].
- **Bottom sheets** (NN/g): for short, contextual tasks, with a visible close
  button and the Back gesture; swipe alone is missed [2]. Scrolling pickers
  frustrate with many values; let users type [1].
- **Speed data.** Numeric keypad 3.41 s per number, stepper 6.02 s, wheel
  6.9 s, with equal accuracy (146 caregivers, randomized crossover) [34]. A
  custom date spinner was the slowest and least liked (CHIRA 2022) [33].
  Wheel faster than dial on the first try, dial faster after practice
  (NordiCHI 2018, abstract) [35]. Purpose-built numeric keyboards have far
  larger keys and fewer typos than the full keyboard [6]. **Gap:** no study
  compares keypad, wheel and dial for a time of day directly.

## R3 Ranges

- One calendar, two taps, the second closes it; both dates typeable [21, 22,
  7]. Two months side by side on the desktop, start and end marked, the span
  highlighted and stable, end dates before the start unavailable [1, 22].
  Phones: tap start then end in a full-screen sheet [7]. Two linked fields,
  each with its own calendar button, are the USWDS form [19]. React Aria's own
  example of a range with gaps is time off that skips weekends [29]. An end
  typed before the start: highlight the whole range and name the rule [15].
- **Thin:** no research on range presets, hover preview, showing a duration,
  or half days — design judgment.

## R4 Accessibility

- **WAI-ARIA APG date picker dialog** [13]: text field with the format linked
  by `aria-describedby`; a button that opens a modal dialog and is renamed
  with the chosen date; month heading live; grid with roving tabindex,
  `aria-selected` on the chosen day. Keys: arrows (day, week), Home/End (start
  and end of the week), Page up/down (month, clamped to its last day),
  Shift + Page up/down (year), Enter/Space choose and close, Escape closes;
  focus opens on the chosen day or today and returns to the button.
- **APG combobox variant** [14]: Down or Alt + Down on the field opens the
  dialog.
- `aria-current="date"` marks today, never in place of `aria-selected` [39].
  Material 3: 48 dp cells, full-date labels, shortcuts in tooltips, no Clear
  button where it is not needed [8]. Hassell: the picker is optional and opened
  by a button, focus moves in and back, selected/today/focused look distinct,
  errors next to the field, never a placeholder in place of a label [26].
- Native `type=date` with assistive technology: Dragon failed in every
  browser, mobile screen readers did not announce errors (2019) [25]; in 2024
  Chrome did not announce today and arrows could leave the dialog [27].
  Keyboard use of any calendar is slow for keyboard-only and screen-reader
  users, so typing must stay [17, 18].

## R5 Weaknesses of the browser's own fields

- Display follows the browser's or system's locale, not the page's [37, 40];
  the page cannot choose 12 or 24 hours, Firefox shows 12-hour despite system
  settings, Safari ignores the system preference on purpose [38, 41, 43].
- `min`/`max` give an error only on submit; iOS Safari's picker does not
  disable days outside them [37, 44, 47]. Clearing differed by Firefox version
  [42]. The picker cannot show ranges or availability [22]. Safari's picker was
  a third of one team's support tickets [48].

## Decisions

| Decision                                                                                                                                                                                                                                      | Rationale                                                                                                                                                                                                        | Alternatives considered                                                                                                   |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------- |
| A text field with a tolerant parser is the input on every device; the calendar opens only from its button or Alt + ↓ (plan D1, D3)                                                                                                            | Typing always works (R1, R4); no mask while typing (M3); `fill()` keeps working (R1); most dates in a time tracker are near today, where the calendar helps — so it is one click away, not in the way of typists | Segmented fields (bits-ui `DateField`): AT gaps, no words, no `fill()`; calendar on focus (Carbon): pops up over typists  |
| Parser reads numbers in the app's order with any separator, digits alone, ISO, words of both languages, weekdays, `+N` (plan D2)                                                                                                              | R1 (Smashing, M3, Fastmail, GOV.UK)                                                                                                                                                                              | Month names (`24. Dez`) — not yet, can follow; nearest year for `24.12` — spec Q1                                         |
| Format as placeholder, the parsed date echoed under the field while typing, examples in the error and in the field's description (plan D4)                                                                                                    | Roselli's echo [24]; hints linked by `aria-describedby` [13]; a permanent hint line under every field would crowd the dialogs                                                                                    | Visible hint under every field (Carbon, GOV.UK): kept for the error and the echo only                                     |
| Calendar per APG, bits-ui grid plus the missing keys, `aria-current="date"` on today, weeks from Monday (plan D5)                                                                                                                             | R4; MOJ uses Monday                                                                                                                                                                                              | Own grid from scratch: more code, same result; bits-ui alone: lacks Page/Home/End                                         |
| Phone: bottom sheet with large days, close button, "Heute"/"Gestern"; typing stays in the field (plan D6, D8)                                                                                                                                 | M3, Apple compact, NN/g sheets (R2); Smashing shortcuts for words the number pad cannot type                                                                                                                     | Full-screen modal (M3): heavier for one tap; field opens the sheet on tap: blocks typing (spec Q3)                        |
| Time: text field with number keypad; choice as two button grids (hour, then five-minute steps) and "Jetzt"; no wheel, no dial (plan D7, D8)                                                                                                   | Keypad fastest for numbers [34]; wheels slowest [33, 34]; M3 allows a button group for preset times [9]                                                                                                          | Wheel (iOS): slowest; dial (M3): modal only and slower at first [35]; ±15 buttons: covered by the grid and the arrow keys |
| Arrow keys: time ± quarter hour, Shift ± 1 min; date ± 1 day, Page ± 1 month (plan D3)                                                                                                                                                        | Quarter hours are the booking grid of the app (calendar drag snaps to 15 min)                                                                                                                                    | Fastmail: ±5 with Shift ±15 — spec Q2                                                                                     |
| Period: two typeable fields, one calendar, two months on the desktop, the field whose button opened it decides the end a click sets, a typed start after the end moves the end, an end before the start is an error naming the rule (plan D9) | R3 (Carbon, NN/g, Smashing, USWDS, GOV.UK)                                                                                                                                                                       | bits-ui `RangeCalendar`: always restarts with the start, so changing only the end needs two clicks                        |
| Half days as checkboxes outside the grid; the day count as a snippet the leave dialog replaces with working days (plan D9)                                                                                                                    | Thin evidence; keep the grid single-purpose (R3)                                                                                                                                                                 | Half days inside the grid (long-press): undiscoverable                                                                    |

## Sources

1. Angie Li, "Date-Input Form Fields: UX Design Guidelines", Nielsen Norman Group, 2017-01-22. https://www.nngroup.com/articles/date-input/
2. Page Laubheimer, "Bottom Sheets: Definition and UX Guidelines", Nielsen Norman Group, 2023-06-11. https://www.nngroup.com/articles/bottom-sheet/
3. Yuxuan (Tammy) Zhou, "Input Steppers", Nielsen Norman Group, 2018-11-11. https://www.nngroup.com/articles/input-steppers/
4. "Designing the Date and Time Selector" (#1944, mostly paywalled), Baymard Institute. https://baymard.com/guidelines/1944-designing-the-date-and-time-selector
5. "Date Picker" design examples, Baymard Institute. https://baymard.com/ecommerce-design-examples/date-picker
6. Christian Holst, "Mobile Touch Keyboards", Baymard Institute, 2015-12-15. https://baymard.com/research-articles/mobile-touch-keyboards
7. "Date pickers – Guidelines", Material Design 3. https://m3.material.io/components/date-pickers/guidelines
8. "Date pickers – Accessibility", Material Design 3. https://m3.material.io/components/date-pickers/accessibility
9. "Time pickers – Guidelines", Material Design 3. https://m3.material.io/components/time-pickers/guidelines
10. "Time pickers – Accessibility", Material Design 3. https://m3.material.io/components/time-pickers/accessibility
11. "TimePicker.md", Material Components for Android. https://github.com/material-components/material-components-android/blob/master/docs/components/TimePicker.md
12. "Pickers", Apple Human Interface Guidelines. https://developer.apple.com/design/human-interface-guidelines/pickers
13. "Date Picker Dialog Example", W3C WAI-ARIA Authoring Practices Guide. https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/examples/datepicker-dialog/
14. "Date Picker Combobox Example", W3C WAI-ARIA Authoring Practices Guide. https://www.w3.org/WAI/ARIA/apg/patterns/combobox/examples/combobox-datepicker/
15. "Date input", GOV.UK Design System. https://design-system.service.gov.uk/components/date-input/
16. "Ask users for dates", GOV.UK Design System. https://design-system.service.gov.uk/patterns/dates/
17. "Date picker", Ministry of Justice Design System. https://design-patterns.service.justice.gov.uk/components/date-picker/
18. "Date picker", U.S. Web Design System. https://designsystem.digital.gov/components/date-picker/
19. "Date range picker", U.S. Web Design System. https://designsystem.digital.gov/components/date-range-picker/
20. uswds/uswds issue #5534 (assistive-technology users typing dates). https://github.com/uswds/uswds/issues/5534
21. "Date picker – Usage", Carbon Design System. https://carbondesignsystem.com/components/date-picker/usage/
22. Vitaly Friedman, "Designing The Perfect Date And Time Picker", Smashing Magazine, 2017-07-05. https://www.smashingmagazine.com/2017/07/designing-perfect-date-time-picker/
23. Vitaly Friedman, "Designing Birthday Picker UX: Simpler Is Better", Smashing Magazine, 2021-05-12. https://www.smashingmagazine.com/2021/05/frustrating-design-patterns-birthday-picker/
24. Adrian Roselli, "Maybe You Don't Need a Date Picker", 2019-07-05, updated 2026-03-18. https://adrianroselli.com/2019/07/maybe-you-dont-need-a-date-picker.html
25. Graham Armfield, "Is input type="date" ready for use in accessible websites?", Hassell Inclusion, 2019-02-12. https://www.hassellinclusion.com/blog/input-type-date-ready-for-use/
26. Graham Armfield, "Collecting dates in an accessible way", Hassell Inclusion, 2019-03-12. https://www.hassellinclusion.com/blog/collecting-dates-accessible/
27. Raghavendra Satish Peri, "Input Type 'date': The Accessibility of HTML Date Picker", DigitalA11Y, 2024-12-04. https://www.digitala11y.com/input-type-date-the-accessibility-of-html-date-picker/
28. "Date and Time Pickers for All", React Aria blog. https://react-aria.adobe.com/blog/date-and-time-pickers-for-all
29. "DateRangePicker", React Aria docs. https://react-aria.adobe.com/DateRangePicker
30. "Date Field", Bits UI docs. https://bits-ui.com/docs/components/date-field
31. Neil Jenkins, "The anatomy of a good date and time widget", Fastmail blog, 2015-12-15. https://www.fastmail.com/blog/the-anatomy-of-a-good-date-and-time-widget/
32. Rivas, Nichols, Horwitz, "Differences in Usability Between Three Date-entry Designs", U.S. Census Bureau RSM2026-08, 2026-08-21. https://www.census.gov/library/working-papers/2026/adrm/rsm2026-08.html
33. Romikaitytė et al., "A Comparison of Date Selection Elements on Mobile Touch Devices in eCommerce Sites", CHIRA 2022. https://www.scitepress.org/Papers/2022/115778/115778.pdf
34. Ehrler et al., "Assessing the Usability of Six Data Entry Mobile Interfaces for Caregivers: A Randomized Trial", JMIR Human Factors 2(2):e15, 2015. https://humanfactors.jmir.org/2015/2/e15/
35. Skogstrøm et al., "A comparison of two smartphone time-picking interfaces: convention versus efficiency", NordiCHI 2018 (abstract). https://doi.org/10.1145/3240167.3240233
36. GOV.UK Design System discussion #2375, "Choosing a date". https://github.com/alphagov/govuk-design-system/discussions/2375
37. "<input type="date">", MDN Web Docs. https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/input/date
38. "<input type="time">", MDN Web Docs. https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/input/time
39. "aria-current", MDN Web Docs. https://developer.mozilla.org/en-US/docs/Web/Accessibility/ARIA/Reference/Attributes/aria-current
40. "Locale-based forms", W3C Internationalization wiki. https://www.w3.org/International/wiki/Locale-based_forms
41. Mozilla bug 1843253, date and time format in input fields. https://bugzilla.mozilla.org/show_bug.cgi?id=1843253
42. Mozilla bug 1811187, clearing the date field. https://bugzilla.mozilla.org/show_bug.cgi?id=1811187
43. WebKit bug 240047, 12/24-hour system setting ignored. https://bugs.webkit.org/show_bug.cgi?id=240047
44. WebKit bug 225639, iOS date picker ignores min/max. https://bugs.webkit.org/show_bug.cgi?id=225639
45. WebKit bug 251544, date fields announced as group. https://bugs.webkit.org/show_bug.cgi?id=251544
46. WebKit bug 268523, value of date fields not read by VoiceOver. https://bugs.webkit.org/show_bug.cgi?id=268523
47. Can I use: date input disables invalid values in the picker. https://caniuse.com/mdn-html_elements_input_type_date_disables_invalid_values_in_picker_ui
48. RobertAKARobin, "Safari's date-picker is the cause of 1/3 of our customer support issues", GitHub Gist. https://gist.github.com/RobertAKARobin/850a408e04d5414e67d308a2b5847378
49. "Input", Playwright docs. https://playwright.dev/docs/input
