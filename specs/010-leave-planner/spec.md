# Feature Specification: Leave planner — entitlement, planning in the calendar, closures and half days

**Feature Branch**: `010-leave-planner` (work happens on `main`; the name labels the folder)

**Created**: 2026-12-05

**Status**: Clarified 2026-12-05 — see [plan.md](plan.md)

**Input**: A leave planner, ideally right in the calendar, with the leave days
entered where the work contracts are. Open question: what happens when the
employer changes and grants more or fewer days than the last one, given the
legal minimum of 20 days in Germany? An organisation or a contract can have
company closure days, and some days need only half a leave day.

## Context

What exists today:

- **Absences** are single days: leave, sick, other, optionally
  half. They are entered one day at a time on the attendance page and show in
  the calendar's month view.
- **Holidays**: imported per region, plus the organisation's own days (also
  with a "half day" flag).
- **Work contracts** are a timeline per person and organisation: valid from,
  weekly hours, note; 0 hours means "left". The working days of the week come
  from the organisation, not from the contract.
- There is no leave entitlement, no balance, no date range, no request or
  approval, no overview of who is away, and no company closure.

Two defects in the time balance, found while reading the code for this spec:

1. On a leave, sick or other absence day the target becomes 0 **and** the day
   is credited, so a full day of leave adds a whole day of overtime to the
   balance, and a half day of leave plus half a day of work adds a whole day
   too. The month total shows a target that includes the credit, so target,
   actual and balance contradict each other.
2. A half holiday of the organisation counts as a full day off: the flag is
   stored but not used.

The planner builds on these days, so fixing them is part of this feature.

## User Scenarios & Testing _(mandatory)_

### User Story 1 - Absence days count correctly in the time balance (Priority: P1)

A day of leave leaves the balance unchanged. Half a day of leave plus half a
day of work also leaves it unchanged. A half holiday halves the day's target.

**Why this priority**: The leave planner counts on these days; today they
inflate the balance.

**Independent Test**: A 40-hour week with one day of leave and four full
working days shows target 40 h, actual 32 h, credit 8 h, balance 0.

**Acceptance Scenarios**:

1. **Given** a contract of 40 h over five days, **When** a full day of leave is
   recorded and nothing is worked, **Then** that day's balance is 0.
2. **Given** the same contract, **When** half a day of leave is recorded and 4 h
   are worked, **Then** the day's balance is 0; with no work it is −4 h.
3. **Given** the organisation's half holiday on 24.12., **When** 4 h are worked,
   **Then** the day's balance is 0.

---

### User Story 2 - Leave days in the contract and a leave balance (Priority: P1)

Where the user keeps their work contracts (profile; for team members also
the member settings), each contract period gets **leave days per year** and
the **working days** of the week (default: the organisation's). The user sees
their balance for the year: entitlement, carried over from last year, taken,
planned, and available. Each figure can be expanded into the lines it is made
of, including the rule that produced it ("6/12 of 30 days, joined on 1 July").

**Why this priority**: Without an entitlement there is nothing to plan against.

**Independent Test**: Enter 30 days on a contract valid all year, record five
days of leave: the balance shows 30 entitlement, 5 taken, 25 available.

**Acceptance Scenarios**:

1. **Given** a contract with 30 days for the full year, **When** the balance
   opens, **Then** the entitlement is 30.
2. **Given** a contract that starts on 15 August with 30 days, **When** the
   balance opens, **Then** the entitlement is 10 (4 full months × 30/12) and the
   explanation names the rule (start after 1 July: one twelfth per full month).
3. **Given** a change from 30 days on five days a week to 24 days on four days
   from 1 July, **Then** the entitlement is 27 (15 + 12), and leave already
   earned is not reduced by the change.
4. **Given** 18 days entered for a five-day week, **When** saved, **Then** a
   warning says that the statutory minimum is 20 days (24 working days on a
   six-day week); saving is still possible.
5. **Given** a contract without leave days (e.g. a freelancer), **Then** no
   balance is shown, and leave days can still be recorded as absences.

---

### User Story 3 - Plan leave in the calendar (Priority: P1)

The user selects days in the calendar — drag across days in the month or year
view, Shift-click from a first day to a last day, or "Urlaub eintragen…" from
a day's context menu — and a dialog shows what the leave will cost, day by day:
weekends and non-working days of the contract cost nothing, holidays cost
nothing, half days of the organisation cost ½, the first and last day can be
taken as half days. The dialog shows the balance after this leave. Saving
records the leave, or sends it as a request where leave needs approval.

**Why this priority**: This is the planner asked for: leave entered where
time is seen, with the arithmetic done by the app.

**Independent Test**: Select Monday 21.12. to Friday 01.01. in the month view:
the dialog counts 21.–23.12. as 1 each, 24.12. as ½ (half day of the
organisation), 25./26.12. and 01.01. as holidays, 28.–30.12. as 1 each, 31.12.
as ½ — 7 days in total — and the balance afterwards.

**Acceptance Scenarios**:

1. **Given** a range over a weekend and a holiday, **When** the dialog opens,
   **Then** those days are listed with "kein Urlaubstag" and the reason.
2. **Given** "Erster Tag halb", **When** saved, **Then** the first day costs ½
   and counts as half a day of leave in the time balance.
3. **Given** a range that costs more than is available, **When** the dialog
   shows it, **Then** it warns with the shortfall; saving is still possible
   (it then needs approval, or shows a negative balance for the user's own
   organisation).
4. **Given** a range with no working day in it, **Then** saving is not offered.
5. **Given** recorded leave, **When** the user right-clicks one of its days,
   **Then** the menu offers: edit the range, withdraw the leave (or the
   request), turn this day into a half day, report sick on this day.
6. **Given** the week view, **Then** leave, holidays and closures show in a row
   for the whole day above the hours, with the same context menu.
7. **Given** the new year view, **Then** twelve months show leave, holidays and
   closures, with the year's balance and the list of leave beside them.

---

### User Story 4 - Company closures and half days (Priority: P1)

The organisation (or, for one person, their contract) defines special days:

- **Closure** (Betriebsurlaub/Betriebsschließung): the company is closed and
  the day is taken as leave by everyone employed that day — recorded
  automatically, costing leave like any other day.
- **Half day** (e.g. Heiligabend, Silvester): the day's target is halved; leave
  on that day costs ½.
- **Holiday** as today: a free day, costs no leave (full or half).

Special days can repeat every year (24.12., 31.12.) and closures can be a
range (27.–31.12.).

**Why this priority**: Without them the balance is wrong every
December.

**Independent Test**: Define a closure from 28. to 30.12. and a yearly half
day on 31.12.: every employed member's balance shows 3 days of closure leave,
and leave on 31.12. costs ½.

**Acceptance Scenarios**:

1. **Given** a closure on working days, **When** it is saved, **Then** each
   member employed on those days has those days as leave, marked
   "Betriebsurlaub", and their balance shows them separately.
2. **Given** a member whose balance does not cover the closure, **Then** the
   days are still recorded, the balance turns negative and both the member and
   the organisation's admins see a notice (without enough leave the employer
   still owes the pay for closure days; the app never makes them unpaid).
3. **Given** a member who reports sick during a closure, **Then** the sick day
   replaces the closure day and the leave day returns to the balance.
4. **Given** a yearly half day on 24.12., **Then** it applies in every year
   without being entered again, and the dialog explains "halber Arbeitstag
   (Organisation)".
5. **Given** a special day for one person only (from their contract), **Then**
   it applies to that person alone.
6. **Given** a closure is deleted, **Then** the leave it recorded is removed and
   the days return to the balances.

---

### User Story 5 - Team overview and approval (Priority: P2)

In a team organisation, the calendar gets a **Team** view: one row per member,
one column per day of the month, leave as bars, requests hatched. Above it,
holidays and closures, and per day how many are away. Members see when
colleagues are on leave or away, but never why someone is away other than
leave. Where leave needs approval, a member's leave is a request; the
organisation's admins get a notification, approve or decline it in the team
view or from the notification, and the member is notified of the decision.

**Why this priority**: The planner for teams; individuals get full value from
stories 2–4 without it.

**Independent Test**: A member requests three days; an admin sees the hatched
bar in the team view, approves it; the member sees the leave as approved and
the balance moves from "planned" to "approved".

**Acceptance Scenarios**:

1. **Given** a pending request, **When** an admin approves it, **Then** it
   counts as leave, the member is notified, and the decision records who and
   when.
2. **Given** a declined request, **Then** its days are free again and the
   member sees the reason if one was given.
3. **Given** a member who is sick, **Then** colleagues see "abwesend", only
   admins see "krank".
4. **Given** a member, **Then** they cannot approve their own request, also not
   through the API.
5. **Given** an approved leave in the future, **When** the member withdraws it,
   **Then** the admins are notified; leave in the past is changed by admins only.
6. **Given** the dialog of story 3, **When** colleagues are on leave on some of
   the days, **Then** it says so ("Lena ist am 23.12. auch im Urlaub").

---

### User Story 6 - Employer change, leaving, and year end (Priority: P2)

The app follows the German rules for a year that is not complete with one
employer, and makes each step visible:

- **Joining**: the full entitlement exists after six months of employment
  (Wartezeit). Joining on or before 1 July gives the full year; joining later
  gives one twelfth per full month.
- **Leaving**: before the six months, or after them in the first half of the
  year, one twelfth per full month; leaving after them in the second half
  keeps the full year. Leave not taken when leaving is paid out
  (Urlaubsabgeltung) and recorded as such.
- **Changing employer** within the year: the new employer owes no leave as far
  as the previous employer already granted or paid out leave for the same year
  (§ 6 BUrlG). The user enters that number from the previous employer's leave
  certificate (Urlaubsbescheinigung); when the previous employment is recorded
  in the same organisation of the app (a personal organisation with several
  employers in its contract history), the app prefills it from its own
  records.
- **Leaving an organisation**: the admin (or the user, in a personal
  organisation) can print the leave certificate for the year: days granted and
  days paid out.
- **Year end**: leave not taken carries over as "Resturlaub", is used first,
  and shows the date by which it must be taken (default 31 March, configurable
  per organisation). Reminders go out before that date.

**Why this priority**: Correct balances in the first and last year of an
employment; rarer than stories 2–4.

**Independent Test**: In a personal organisation, employer A (30 days) until
30.06., employer B (24 days) from 01.07., 15 days taken at A: B's entitlement
for the year is 24, minus 15 granted by A = 9.

**Acceptance Scenarios**:

1. **Given** the reference cases in _Rules the computation follows_, **Then**
   the computed entitlement equals the expected value in every case.
2. **Given** a contract row with another employer than the row before, **When**
   saved, **Then** it starts a new employment (new Wartezeit, § 6 field shown).
3. **Given** an employment in another organisation of the app, **Then** its
   data is never read for the § 6 number; the user types it.
4. **Given** an exit with 2,5 days left, **Then** the balance offers
   "Abgeltung buchen" (admin, or the user in a personal organisation), and the
   leave certificate shows them as paid out.
5. **Given** 3 days left at year end, **Then** next year shows 3 days
   "Resturlaub 2026, zu nehmen bis 31.03.2027", and leave in January takes
   them first.

### Edge Cases

- Leave over the year boundary costs each day in its own year.
- A range that crosses a contract change uses each day's contract (working
  days, employment).
- Days before the contract starts or after it ends cost nothing and are listed
  as "nicht beschäftigt".
- Sick on a day of leave (§ 9 BUrlG): the sick day replaces the leave day and
  returns it; the dialog notes that this needs a medical certificate.
- Fractions: partial entitlements are kept to two decimals; under § 5 (2)
  BUrlG fractions of at least half a day round up to a full day, smaller ones
  are kept exactly, never rounded down.
- A half day of leave on an organisation's half day costs ½, not ¼.
- A day can have one absence; a half day of leave and a half day sick on the
  same day are out of scope.
- Changing leave days on a contract later recomputes the balance of every year
  it touches; recorded leave stays.
- Existing single-day leave entries count as approved leave; existing own
  holidays of organisations stay holidays.
- A closure added after a member already planned leave on those days does not
  count those days twice.
- Special leave (wedding, moving, "Sonderurlaub") stays the absence type
  "other" and never costs leave.

## Requirements _(mandatory)_

### Functional Requirements

**Time balance**

- **FR-001**: On a day with leave, sickness or another absence, the day's target
  MUST stay the contract's target and the absence MUST be credited (½ for a
  half day), so a fully covered day balances to 0. Week and month totals MUST
  satisfy balance = actual + credit − target.
- **FR-002**: A half special day (holiday or half working day) MUST halve the
  day's target.

**Contract and entitlement**

- **FR-003**: A contract period MUST hold leave days per year (optional), the
  working days of the week (default: the organisation's), and, in a personal
  organisation, the employer's name. The daily target MUST use the contract's
  working days.
- **FR-004**: The app MUST compute the entitlement per person, organisation and
  calendar year by the rules in _Rules the computation follows_, and show how
  it was computed.
- **FR-005**: An entitlement MUST be overridable per year with a note (for
  contract or collective agreement rules the app does not model); the override
  and its author are shown.
- **FR-006**: Leave days below the statutory minimum (24 working days on a
  six-day week, scaled to the contract's working days) MUST trigger a warning,
  not a refusal.
- **FR-007**: The balance MUST be traceable: entitlement, carry-over,
  adjustments (previous employer, payout, correction, forfeiture — each with
  date, note and author), leave taken, leave planned, available.

**Planning**

- **FR-008**: Leave MUST be recorded as a range with optional half first and
  last day; the cost MUST be computed per day: 0 on non-working days of the
  contract, holidays and days without employment; ½ on half days; 1 otherwise.
- **FR-009**: The leave dialog MUST show the cost per day with the reason, the
  total, and the balance after saving, before anything is saved.
- **FR-010**: The calendar MUST let the user start the dialog from a day
  selection (drag, Shift-click) in the month and year views, from the context
  menu of a day in every view, and from an "all-day" row in the week view.
- **FR-011**: The calendar MUST offer a year view with all leave, holidays and
  closures of the year and the balance beside it.
- **FR-012**: Recording sickness on a day of leave MUST replace the leave for
  that day and return it to the balance.

**Special days**

- **FR-013**: Organisations MUST be able to define special days — holiday,
  half working day, closure — for a date, a date range (closures), or a
  recurring date each year; a special day MAY apply to one person only.
- **FR-014**: A closure MUST record leave for every person employed on its
  working days, marked as closure leave, without double-counting leave already
  planned; deleting the closure removes that leave.
- **FR-015**: A closure that exceeds a person's balance MUST still be recorded;
  the negative balance MUST be shown to the person and to the admins.

**Team and approval**

- **FR-016**: Team organisations MUST be able to require approval for leave
  (setting, on by default); requests go to the admins, decisions go to the
  requester; nobody approves their own request — an admin's request goes to
  another admin and is approved automatically when there is none.
- **FR-017**: The calendar MUST offer a team view of a month: members by day,
  approved and requested leave, other absences without their reason for
  non-admins, holidays and closures, a count per day.
- **FR-018**: Withdrawing approved future leave MUST notify the admins; leave
  in the past MUST be changeable by admins only.

**Employer change and year end**

- **FR-019**: A contract row MUST start a new employment when it is the first,
  follows an exit (0 hours), or names another employer than the row before.
- **FR-020**: For an employment starting within a year, the user MUST be able
  to enter the leave granted or paid out by previous employers in that year;
  the app prefills it only from employments recorded in the same organisation.
- **FR-021**: At an exit, the remaining leave MUST be shown with the option to
  record it as paid out; a leave certificate for the year (granted, paid out)
  MUST be printable.
- **FR-022**: Leave not taken MUST carry over to the next year as a separate
  part with a deadline (organisation setting, default 31 March); leave taken
  uses it first; reminders MUST go out in January, in February and two weeks
  before the deadline, once each across all replicas. Carry-over MUST NOT
  forfeit by itself: after the deadline it is marked, and an admin (the owner
  in a personal organisation) books the forfeiture or extends the deadline.

**Access**

- **FR-023**: Every leave write MUST be checked on the server for the
  organisation it touches: members record or request their own leave; in team
  organisations only admins change contracts (including weekly hours),
  entitlements, overrides, adjustments and special days; in a personal
  organisation the owner does.

### Key Entities

- **Employment**: a run of contract periods of one person in one organisation
  with the same employer, from a start to an exit; the unit for waiting time,
  partial entitlement and the previous-employer deduction.
- **Contract period** (exists): valid from, weekly hours, now also leave days per
  year, working days, employer (personal organisations).
- **Leave year**: person × organisation × calendar year — computed entitlement,
  optional override, carry-over in with deadline.
- **Leave adjustment**: a dated line in the leave year with a kind (previous
  employer, payout, correction, forfeiture), days, note, author.
- **Leave**: a range of days with half first/last day, kind (leave, closure
  leave), status (requested, approved, declined, withdrawn), who decided and
  when, note.
- **Special day**: organisation-wide or for one person; a date, a range or a
  yearly date; kind holiday, half working day or closure; full or half.
- **Absence day** (exists): one day of leave, sickness or other; for leave it
  follows from the leave ranges.

## User experience

How the planner fits into the screens that exist. Texts are the German UI.

**Kalender — four views: Woche · Monat · Jahr · Team**

- _Monat_ (exists): leave days filled in the leave colour, requests hatched,
  half days half filled, closures in the organisation's colour with
  "Betriebsurlaub", holidays grey with their name. Dragging over days (mouse,
  pen) or clicking a first and Shift-clicking a last day selects a range; a
  bar appears under the selection: "4 Urlaubstage · Urlaub eintragen".
  The day menu gains "Urlaub eintragen…", "Halber Urlaubstag", "Krank melden",
  and on a day of leave "Urlaub bearbeiten…", "Urlaub zurückziehen". A line
  above the grid: "Urlaub 2026: 9 von 30 Tagen verfügbar".
- _Woche_ (exists): an all-day row under the day headers with chips —
  "Urlaub", "½ Urlaub", "Betriebsurlaub", the holiday's name, "Krank" — and
  the same menu on the row and the headers.
- _Jahr_ (new): twelve small months, the same colours, range selection as in
  the month; on the right the balance card — Anspruch 30 · Rest 2025 3 (bis
  31.03.) · genommen 18 · geplant 6 · verfügbar 9 — each figure expandable,
  and below it the year's leave with status.
- _Team_ (new, team organisations): members down, days of the month across;
  the header row shows holidays, closures and "3 abwesend" per day; admins see
  requests with ✓/✗ on the bar, and a filter "Offene Anträge".

**Urlaubsdialog** (one dialog for record and request): Von / Bis
(prefilled from the selection), "Erster Tag halb", "Letzter Tag halb", note;
the list of days with their cost and reason ("Do 24.12. — ½, halber Arbeitstag
(Organisation)", "Fr 25.12. — Feiertag"), the total, "danach verfügbar: 3,5";
warnings for shortfall and for colleagues on leave. Button "Eintragen" or,
with approval, "Beantragen".

**Profil → Arbeitsverträge** (exists): the table gains "Urlaub/Jahr" and
"Arbeitstage"; the row form gains Urlaubstage pro Jahr, Arbeitstage
(Mo–So chips, default the organisation's), in a personal organisation
"Arbeitgeber". When the row starts a new employment within a year, a field
appears: "Bereits gewährter oder abgegoltener Urlaub {Jahr} bei früheren
Arbeitgebern" with the hint to the leave certificate, prefilled where the app
knows it. Below the table, the balance card of the current year with
"So wird gerechnet".

**Einstellungen → Arbeitszeit** (exists): a section "Urlaub" — default leave
days for new contracts, "Urlaub muss genehmigt werden", "Resturlaub zu nehmen
bis" (31.03., 30.06., custom, no deadline). The section "Eigene Feiertage"
becomes "Besondere Tage": a list with kind (Feiertag, halber Arbeitstag,
Betriebsurlaub), ½, "jährlich", and quick choices "Heiligabend ½",
"Silvester ½", "Betriebsurlaub zwischen den Jahren".

**Einstellungen → Benutzer** (exists): next to "Verträge", "Urlaubskonto" per
member — balance, override, adjustments, "Abgeltung buchen",
"Urlaubsbescheinigung drucken".

**Dashboard**: a small card "Urlaub: 9 Tage verfügbar · nächster 22.12.–02.01.";
for admins "2 offene Anträge".

**Benachrichtigungen**: new request (admins), decision (requester), closure
with negative balance, carry-over deadline approaching.

## Rules the computation follows (Germany)

Sources: Bundesurlaubsgesetz §§ 1, 3–7, 9, 13; BAG of 10 Feb 2015 (9 AZR
53/14) on changing working days; BAG of 5 Dec 2023 (9 AZR 230/22) on § 6
covering contractual leave too. The app proposes; contracts and collective
agreements can differ (override, FR-005). The balance card says so: "Berechnung
nach BUrlG, keine Rechtsberatung".

- The leave year is the calendar year (§ 1).
- Minimum 24 working days on a six-day week (§ 3) = 20 on five days, scaled by
  working days per week; a contract can only give more (§ 13).
- Full entitlement after six months of employment (§ 4); after that, at the
  start of every year.
- One twelfth per full month of employment (§ 5 (1)) when the six months are
  not reached within the year of joining (joined after 1 July), when leaving
  before them, or when leaving after them by 30 June. Leaving after 30 June
  with the six months reached keeps the full year.
- Fractions ≥ ½ round up to a day (§ 5 (2)); smaller ones are kept.
- Leave taken beyond the partial entitlement before leaving in the first half
  cannot be reclaimed (§ 5 (3)): the balance becomes negative, nothing more.
- A new employer owes no leave as far as a previous one granted or paid out
  leave for the same year (§ 6 (1)); the previous employer issues a
  certificate (§ 6 (2)).
- Leave is taken in the year; carry-over until 31 March, contracts may allow
  longer (§ 7 (3)); leave not taken at the end of employment is paid out
  (§ 7 (4)). Forfeiture also requires that the employer asked the employee to
  take the leave and warned of the deadline (BAG since 2019) — hence the
  reminders.
- Sick days with a medical certificate during leave do not count as leave (§ 9).
- When the working days per week change within a year, each part of the year
  earns at its own rate and leave already earned is not reduced (BAG 2015).
  The app splits the year into twelfths per calendar month and a broken month
  by its days.

Reference cases (five-day week unless noted) — each becomes a test:

| #   | Situation                                                                              | Entitlement in the year         |
| --- | -------------------------------------------------------------------------------------- | ------------------------------- |
| R1  | 30 days, employed all year                                                             | 30                              |
| R2  | 30 days, joins 1 May (six months reached 31 Oct)                                       | 30                              |
| R3  | 30 days, joins 15 Aug                                                                  | 4 full months → 10              |
| R4  | 30 days, joins 15 Nov                                                                  | 1 month → 2,5 → rounded up to 3 |
| R5  | 30 days, employed for years, leaves 30 Apr                                             | 4/12 → 10                       |
| R6  | 30 days, employed for years, leaves 31 Aug                                             | 30                              |
| R7  | 30 days, joins 1 Feb, leaves 31 May (before six months)                                | 4/12 → 10                       |
| R8  | 30 days on 5 days until 30 Jun, 24 days on 4 days from 1 Jul                           | 15 + 12 = 27                    |
| R9  | Employer A 24 days until 30 Apr (8 taken), employer B 30 days from 1 May               | A: 8 · B: 30 − 8 = 22           |
| R10 | Employer A 30 days until 30 Jun (15 taken), employer B 24 days from 1 Jul              | A: 15 · B: 24 − 15 = 9          |
| R11 | Employer A 30 days until 31 Jul (20 taken, 10 paid out), employer B 24 days from 1 Aug | A: 30 · B: 10 − 30 → 0          |
| R12 | Closure 28.–30.12. (Mon–Wed), member with 1 day left                                   | balance −2, notice              |
| R13 | Leave 21.12.–01.01. with 24./31.12. half days and 25./26.12., 01.01. holidays          | costs 7                         |
| R14 | Ten days of leave, three of them sick with certificate                                 | costs 7                         |

R10 answers the question above: the 20-day minimum is per person and calendar
year, not per employer. Each employer owes its own share; the next one deducts
what the previous one granted or paid out in the same year. If the next
employer grants fewer days, the year ends at the next employer's level
(24 here, above the minimum of 20); the higher rate of the old contract does
not travel along. If the old employer already granted the whole year (R11),
the new one owes nothing more for that year.

## Success Criteria _(mandatory)_

### Measurable Outcomes

- **SC-001**: A week of leave over a holiday is entered from the calendar in at
  most three actions (select, check, save), and the dialog shows its exact cost
  before saving.
- **SC-002**: Every reference case R1–R14 yields the expected value in an
  automated test; a selection also runs through the API.
- **SC-003**: In 100 % of days with an absence, the day's balance equals actual
  - credit − target, and month totals agree (test over a month with every
    absence kind).
- **SC-004**: No member can read another member's absence reason other than
  leave, approve their own request, or change a contract or an entitlement in
  a team organisation (API tests).
- **SC-005**: Every flow of stories 1–6 has a Playwright test that drives the
  browser.

## Clarifications

### Session 2026-12-05

The three recommendations were accepted:

- Q1: Does leave need approval in team organisations? → A: An organisation
  setting "Urlaub muss genehmigt werden", on by default for team
  organisations; personal organisations have no approval. An admin's own
  request is approved by another admin, automatically when there is none.
- Q2: Does carried-over leave forfeit automatically at the deadline? → A:
  Never automatically. The app reminds in January, in February and two weeks
  before the deadline (kept as notifications, which documents the employer's
  duty to warn); after the deadline the rest shows "Frist abgelaufen", and an
  admin — or the owner of a personal organisation — books the forfeiture or
  extends the deadline.
- Q3: Who may change contracts and leave entitlements in a team organisation?
  → A: Only admins: contracts (including weekly hours, which members can
  change for themselves today), entitlements, overrides, adjustments and
  special days. Members see their own and record or request leave. In a
  personal organisation the owner does all of it.

### Decided by the implementer

- Leave is counted in working days of the person's contract, in half-day steps;
  computed entitlements keep two decimals.
- Special days have three kinds (holiday, half working day, closure), each
  organisation-wide or for one person; "special day in the contract" means a
  special day for that person.
- Leave is planned in the calendar; the balance is shown in the calendar's year
  view, the profile and the dashboard. No new top-level navigation item.
- Overtime days off ("Gleittag", time off in lieu) are not leave and stay out of
  this feature.

## Assumptions

- German law is the default for computing entitlements; organisations outside
  Germany use the override.
- Holidays come from the organisation's subscribed regions and own days, as
  today; a person working in another region than the organisation uses
  person-specific special days.
- Dates of leave are calendar days in the server's `TZ`, like holidays.
- Leave pay (Urlaubsentgelt), payroll, irregular rosters (rolling shifts),
  leave years other than the calendar year, extra days for severe disability
  or minors as separate fields, substitutes and calendar export (iCal) are out
  of scope; extra days are entered as part of the leave days per year.
