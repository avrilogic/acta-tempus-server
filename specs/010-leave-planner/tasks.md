# Tasks: Leave planner — entitlement, planning in the calendar, closures and half days

**Input**: [spec.md](spec.md), [plan.md](plan.md) · **Status**: built (phases 1–3 and 5 on 2026-12-06, phase 4 and docs on 2026-12-07)

Phases follow the plan's delivery steps; each is deployable on its own. Tests
come first in every phase.

## Phase 1: User story 1 – absence days in the time balance (P1)

- [x] T001 Test: `api.spec.ts` — a month with full leave, half leave with work, sickness, other and a half holiday; each day balances, totals agree
- [x] T002 `buildAttendanceDay`: target stays on absence days, the absence is credited; a half holiday halves the target (D1)
- [x] T003 Totals show the target still to work (target − credit): attendance page week/month, calendar month, today's target in the layout; the attendance week card picked no days (broken week number) and now compares Mondays

## Phase 2: Foundation (US2, US4 data)

- [x] T004 Test: `e2e/leave-rules.spec.ts` with R1–R14 against the pure modules (no browser; run with `E2E_BASE_URL` set so no server starts)
- [x] T005 `src/lib/leave/entitlement.ts`: employments, full year or twelfths, monthly rate, rounding, minimum; structured lines the UI renders (D4)
- [x] T006 `src/lib/leave/days.ts`: day cost with holiday share, sickness, closure, half first/last day (D3); `balance.ts` for the ledger (D5)
- [x] T007 Migration `0006_leave.sql`: organisation settings, contract fields, `leaves`, `special_days`, `leave_years` (+ `carry_in`), `leave_adjustments` (+ `effective_on`), data copy (D11)
- [x] T008 Abilities `leave:approve`, `leave:manage:all`, `leave:manage:own`; `holidays:manage` for solo
- [x] T009 Contracts admin-only in team organisations (D9); new contract fields in `upsertContract`; test the permission matrix
- [x] T010 `src/lib/server/leave.ts`: load a person's days (contracts, special days, holidays, absences, leaves, legacy rows) and balance (D5)
- [x] T011 `worktime.specialDays.*`, wrappers `addHoliday`/`deleteHoliday`, `worktime.updateLeaveSettings`; tests
- [x] T012 `leave.balance`, `leave.days`, and as API `leave.setYear`, `leave.addAdjustment`/`deleteAdjustment`; tests (R2, R10, R12 through the API)
- [x] T013 UI: `WorkContractsPanel` fields and read-only mode, the same fields in the member dialog, `SpecialDaysPanel` (settings, profile for solo), `LeaveSettingsCard`, `LeaveBalanceCard` in the profile; browser test `e2e/leave.spec.ts`
- [x] T014 Attendance day through `days.ts` (contract working days, special days, half holidays, closures); missing-time reminder skips leave and closures

## Phase 3: User stories 3 and 4 – leave in the calendar, closures

- [x] T015 Test: `e2e/leave.spec.ts` — month selection → dialog → saved; half first day; closure in the balance; sick day returns a leave day
- [x] T016 `leave.preview`, `leave.create/update/withdraw` (without approval yet); `attendance.addAbsence` vacation → leave
- [x] T017 `LeaveDialog.svelte` hosted in the layout (`openLeaveDialog`), day list, warnings; the period with half days is `DateRangeInput halfDays` from `specs/011` (its `summary` snippet shows the working days of `leave.preview`)
- [x] T018 `calendar-selection.ts`; month: leave colours, selection bar, day menu
- [x] T019 Week: all-day row with chips and menu
- [x] T020 Year view `CalendarYear.svelte` with balance and list; `?view=year`
- [x] T021 Closure negative-balance notice (D6)

Built differently in phase 3 (2026-12-06):

- Leave is approved at once in every organisation until phase 4 brings
  approval; members record and change only days from today on (FR-018), the
  past is for admins and the owner of a personal organisation.
- One leave per day: an overlapping range is refused (409), an advisory lock
  per person keeps two replicas from saving overlaps at the same time.
- "Halber Urlaubstag" on a day inside a range splits the leave in two.
- Leave is never deleted: `attendance.deleteAbsence` on a leave withdraws it;
  the attendance page opens the dialog for a day of leave instead of a bin.
- The closure notice uses the preference "team" (a preference "leave" comes
  with the notifications of phase 4).
- Found on the way: the attendance page sent `toISOString()` dates, a day early
  east of UTC; it sends the local day key now.

## Phase 4: User story 5 – approval and team

- [x] T022 Test: api `leave.decide` (own request refused, sole admin auto, stale version 409), privacy of `leave.team`; browser approval flow
- [x] T023 Approval rules (D8), notifications `leave.requested/decided/withdrawn`
- [x] T024 Team view `CalendarTeam.svelte`, `?view=team`; approve/decline on the bar
- [x] T025 Dashboard leave card; open requests for admins

Built differently in phase 4 (2026-12-07):

- Who records decides with it: an admin recording a member's leave approves
  it at once (`decided_by` set); a member's own leave is a request when the
  organisation requires approval; an admin's own goes to the other admins,
  approved at once without one. Changing approved leave by its owner makes it
  a request again; the split of a half day keeps the status.
- Request notices carry the version in their dedupe key, so a request changed
  after approval reaches the admins again; decided or withdrawn requests mark
  all request notices of that leave as read.
- Notifications of leave have their own switch "Urlaub" on the notification
  settings (preference `leave`), the carry-over reminder stays always on.
- The team view decides from a list of open requests above the grid and from
  a requested day; a filter shows only people with a request. Members see
  "abwesend" and no notes of others.
- Found on the way: a personal organisation could not reach its holiday
  regions or its recording mode (specs/012): `/settings/worktime` sends solo
  accounts to the profile, which had neither. Both are in the profile now
  (`HolidayRegionsPanel`, `RecordingSettingsCard`).

## Phase 5: User story 6 – employer change, exit, year end

- [x] T026 Test: api `proposePreviousEmployer`, adjustments, carry-over and deadline, certificate; reminder dedupe
- [x] T027 New employment on contract rows (employer field), § 6 prompt with proposal (D10)
- [x] T028 `LeaveAccountDialog` (override, adjustments, payout, forfeiture, deadline extension) in member settings and profile (solo)
- [x] T029 Print view `/leave/certificate`
- [x] T030 Carry-over reminders (D13)

Built differently in phase 5 (2026-12-06):

- The § 6 number of a new employment is one booking per start day:
  `leave.setPreviousEmployer` replaces it, 0 removes it. The field shows when
  a new contract row starts an employment after 1 January (first row, after an
  exit, another employer: `startsEmploymentMidYear`), in the profile and in the
  member settings; the proposal counts leave and closure days and payouts of
  earlier employments in the same organisation up to the day before.
- The leave account dialog books payout and forfeiture with positive days and
  stores them negative; "Abgeltung buchen" appears for an exit inside the year
  with days left, "Verfall buchen" after the deadline.
- The certificate is a page of the app (`/leave/certificate`) whose print
  styles hide the app around it; with several employments in a year it offers
  each.
- Carry-over reminders run once a day per pod in the hours of the
  missing-time reminder and send only the latest milestone reached; the type
  `reminder.carryover` has no preference to switch off.
  `notifications.runReminders` takes an optional `now` for tests.

## Phase 6: Docs

- [x] T031 i18n de/en throughout, `CLAUDE.md` (routes, key files, conventions), `specs/README.md`
