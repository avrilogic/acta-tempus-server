# Implementation Plan: Leave planner — entitlement, planning in the calendar, closures and half days

**Branch**: `010-leave-planner` (on `main`) | **Date**: 2026-12-05 | **Spec**: [spec.md](spec.md)

## Summary

Leave becomes its own record: a **range** with half first/last day and a status,
next to the existing single-day absences, which keep sickness and "other". A
pure module computes, for one person and organisation, what each day costs
(working days of the contract, holidays, half days, closures, sickness) and
what the year's entitlement is (BUrlG rules over the contract timeline). The
balance is a ledger: computed entitlement or override, carry-over, adjustments,
leave taken and planned. Special days (holiday, closure, each full or half,
organisation-wide or for one person, single, range or yearly) replace the
organisation's own holidays. Closures are not copied into leave rows; the
computation applies them to everyone employed, so joins, contract changes and
deleting a closure need no bookkeeping. The calendar gets the leave dialog,
range selection, an all-day row in the week, a year view and a team view;
approval runs through notifications. First of all, the time balance stops
crediting absence days twice.

## Technical Context

SvelteKit 2, Svelte 5 runes, tRPC v11, Drizzle on PostgreSQL, shadcn-svelte.
No new dependency. One additive migration (`0006_leave.sql`) with a data copy;
a later release removes the copied legacy rows (expand → contract). Tests:
Playwright for flows and API; the pure computation is tested in Playwright
spec files that use no browser (`e2e/leave-rules.spec.ts`), so no unit test
runner is added.

## Constitution Check

| Principle                | Touched | How it holds                                                                                                                                                                                                                                                               |
| ------------------------ | ------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| I. Stateless replicas    | yes     | All state in PostgreSQL; balances are computed per request. Carry-over reminders run in the existing reminder tick on every pod and collapse on their dedupe key, like the missing-time reminder.                                                                          |
| II. Access on the server | yes     | New abilities `leave:approve`, `leave:manage:all`, `leave:manage:own`; every procedure scopes IDs to `ctx.user.orgId`; nobody decides their own request; non-admins get other members' absences without type. Contracts in team organisations become admin-only (spec Q3). |
| III. Bookings never lost | yes     | `time_entries` untouched. Leave is never deleted by the requester once approved: it is withdrawn (status), and changes in the past are admin-only. The migration copies legacy rows and keeps them for the previous release's code.                                        |
| IV. Time is unambiguous  | yes     | Leave and special days are calendar days (`day()` columns, local midnight in `TZ`), compared by `localDateKey`; ranges are inclusive on both ends. Entitlements are days with two decimals, never hours.                                                                   |
| V. Tests drive the flows | yes     | `e2e/leave-rules.spec.ts` (R1–R14 against the pure module), `e2e/api.spec.ts` (every `leave.*` and changed `worktime.*` procedure, permissions), `e2e/leave.spec.ts` (browser: dialog from month selection, half days, closure, approval, year and team views).            |
| VI. German UI            | yes     | All text through `i18n` (`leave.*`, `specialDays.*`, `calendar.view.year/team`, `notify.leave.*`); server errors German like the existing routers.                                                                                                                         |

## Decisions

- **D1 Absence days balance (US1).** `buildAttendanceDay` keeps the target on
  absence days and credits the absence: `target = base × (1 − holidayShare)`,
  `credit = base × coveredShare`, `balance = actual + credit − target`. A half
  holiday has `holidayShare = ½`. Month and week totals show Σ target (today
  they add the credit to the target). This ships first, alone.
- **D2 Leave is a range table** (`leaves`), not rows per day: one request is
  one row with one status and one decision. Single-day `work_absences` keep
  `sick` and `other`; new leave is never written there.
- **D3 Day cost is one pure function** (`src/lib/leave/days.ts`, relative
  imports only, so Playwright can load it): per day, capacity = 1 minus the
  holiday share; a full sickness/other absence takes the whole day (§ 9); a
  closure takes its share first; leave takes what is left, ½ on a half
  first/last day. Not employed or not a working day of the contract → 0 with
  a reason. The dialog, the balance, the calendar and the attendance day all
  use it.
- **D4 Entitlement is one pure function** (`src/lib/leave/entitlement.ts`):
  contract rows → employments (a new one at the first row, after a 0-hours
  row, or when the employer differs) → per employment and year: full year or
  twelfths per BUrlG § 4/5; within a year, each calendar month earns 1/12 of
  the rate valid in it, a broken month by days (spec R8); twelfths for full
  months of employment counted from the start day; § 5 (2) rounding only on
  partial entitlements. The result carries the lines that explain it.
- **D5 Balance is a ledger**, computed by the pure `src/lib/leave/balance.ts`
  from rows that `src/lib/server/leave.ts` loads: entitlement (or the year's
  override) + carry-in − taken − planned + adjustments. Carry-in is the
  previous year's available amount, negative too (an advance stays visible);
  leave in the new year uses a positive carry-in first until its deadline.
  After the deadline the unused rest is marked, never removed (spec Q2): an
  admin books a `forfeiture` adjustment or extends the deadline on the leave
  year. The chain starts at the first tracked year — the earliest recorded
  leave, leave-year row or adjustment, at the latest the current year — with
  carry-in 0 unless set by hand (`leave_years.carry_in`): the app knows
  nothing about leave before the person recorded any. A year without leave
  days on the contract (and no override) has no account and carries nothing.
  `previous_employer` adjustments are deducted inside the entitlement, from
  the employment their date falls in, at most down to 0 (R11).
- **D6 Closures are computed, not copied.** A closure special day applies to
  every person whose contract makes the day a working day; leave already on
  that day is not counted twice (D3). Deleting the closure is the whole undo.
  A negative balance caused by a closure notifies the person and the admins
  once per closure (dedupe key).
- **D7 Special days replace the own holidays.** `special_days` has kind
  `holiday` | `closure`, `half_day`, `user_id` (null = organisation), a date
  range (`date_from` = `date_to` for one day) and `yearly` (single dates:
  month and day repeat). "Halber Arbeitstag" in the UI is a half holiday.
  Imported holidays stay as they are; a special day on the same date wins.
- **D8 Approval** (spec Q1): `organizations.leave_approval` (default true; only
  read for team organisations). A request is `approved` at once in a personal
  organisation, with approval off, or from an admin when no other admin
  exists; otherwise `requested`, and the other admins are notified. Editing
  approved future leave with approval on puts it back to `requested`.
  Optimistic `version` on every change, 409 when stale, as in `timer.update`.
- **D9 Contracts are admin-only in team organisations** (spec Q3):
  `upsertContract`/`deleteContract` need `attendance:manage:all`, also for the
  own row, except in a personal organisation. `WorkContractsPanel` gets a
  read-only mode for members.
- **D10 Previous employer (§ 6).** A contract row that starts a new employment
  inside a year asks for the leave granted or paid out by previous employers
  in that year and stores it as a `previous_employer` adjustment. The server
  proposes a value only from earlier employments of the same person in the
  same organisation (taken + paid out in that year); nothing is read across
  organisations.
- **D11 Legacy rows during the rollout.** `0006` copies organisation-wide rows
  of `work_absences` into `special_days` and `vacation` rows into `leaves`,
  keeping their IDs, and leaves the originals for the previous release. The new
  code reads legacy rows only where no copy with the same ID exists (rows an
  old pod writes during the rollout). Release 011 or later copies leftovers,
  deletes the originals and drops that read.
- **D12 Calendar data.** One query `leave.days({ from, to })` returns, per day,
  the cost breakdown of D3 with the leave rows and special days behind it; the
  week's all-day row, the month, the year and the attendance day read it.
  `leave.team` returns members × days for the team view. The year view loads
  one call for the year, not twelve.
- **D13 Notifications.** New types `leave.requested`, `leave.decided`,
  `leave.withdrawn`, `leave.negativeBalance` (preference `leave`) and
  `reminder.carryover`, which cannot be switched off: it documents the
  employer's duty to warn (spec Q2). Milestones: 15 January, 15 February,
  deadline − 14 days, dedupe key `carryover:<org>:<year>:<milestone>`.
- **D14 Tests of the computation without a new runner.** Playwright runs spec
  files that only import `src/lib/leave/*.ts` and call `expect`, without a page;
  they take milliseconds. R1–R14 live there; `api.spec.ts` repeats R2, R10 and
  R12 through tRPC with contracts set over the API.

## Data Model (`0006_leave.sql`)

```text
organizations          + leave_approval boolean not null default true
                       + leave_carryover_until text not null default '03-31'   -- MM-DD, '' = no deadline
                       + default_leave_days double precision                    -- for new contracts

work_time_contracts    + leave_days_per_year double precision                   -- null = no leave account
                       + work_days text                                         -- JSON ISO days, null = organisation's
                       + employer text not null default ''                      -- personal organisations

leaves                 id, org_id → organizations (cascade), user_id → users (cascade),
                       date_from day, date_to day, half_start bool, half_end bool,
                       status text  -- requested | approved | declined | withdrawn
                       note text, decision_note text, decided_by → users (set null), decided_at bigint,
                       created_by → users (set null), created_at bigint, updated_at bigint, version int
                       index (org_id, user_id, date_from), index (org_id, status)
                       check (date_to >= date_from)

special_days           id, org_id → organizations (cascade), user_id → users (cascade, null = all),
                       kind text  -- holiday | closure
                       half_day bool, date_from day, date_to day, yearly bool, note text,
                       created_by → users (set null), created_at bigint
                       index (org_id, date_from); check (date_to >= date_from); check (not yearly or date_to = date_from)

leave_years            user_id, org_id, year int — primary key (user_id, org_id, year)
                       override_days double precision, override_note text,
                       carry_in double precision  -- set by hand, null = computed (D5)
                       carryover_until text  -- YYYY-MM-DD, null = organisation default
                       updated_by → users (set null), updated_at bigint

leave_adjustments      id, user_id → users (cascade), org_id → organizations (cascade), year int,
                       kind text  -- previous_employer | payout | correction | forfeiture
                       days double precision  -- signed change of the available amount;
                                              -- previous_employer: days granted elsewhere (positive)
                       effective_on day      -- previous_employer: a day of the employment it reduces
                       note text, created_by → users (set null), created_at bigint
                       index (org_id, user_id, year)
```

Data copy in the same migration: `work_absences` with `user_id is null` →
`special_days` (`holiday`, same `half_day`, same ID); `type = 'vacation'` →
`leaves` (`approved`, one day, `half_start = half_day`, same ID).

## API (tRPC)

New router `leave` (all scoped to `ctx.user.orgId`):

| Procedure                                                                  | Who                                                | What                                                                     |
| -------------------------------------------------------------------------- | -------------------------------------------------- | ------------------------------------------------------------------------ |
| `preview({ from, to, halfStart, halfEnd, id? })`                           | self                                               | day list with cost and reason, total, balance after, colleagues on leave |
| `create(...)` / `update({ id, version, ... })`                             | self; `leave:manage:all` for others                | D8 status rules; past leave admin-only                                   |
| `withdraw({ id, version })`                                                | self (future), `leave:manage:all`                  | status `withdrawn`, admins notified if it was approved                   |
| `decide({ id, version, approve, note })`                                   | `leave:approve`, never own (unless sole admin, D8) | approve or decline, requester notified                                   |
| `days({ from, to, userId? })`                                              | self; `leave:manage:all` for others                | D12, at most 400 days                                                    |
| `balance({ year, userId? })`                                               | self; `leave:manage:all` for others                | ledger with explanation lines                                            |
| `team({ from, to })`                                                       | members of a team organisation                     | members × days; absence type only with `absences:read:all`               |
| `setYear({ userId, year, overrideDays?, overrideNote?, carryoverUntil? })` | `leave:manage:all`; `leave:manage:own` for self    | override, deadline extension                                             |
| `addAdjustment` / `deleteAdjustment`                                       | same                                               | previous employer, payout, correction, forfeiture                        |
| `proposePreviousEmployer({ userId, validFrom })`                           | same                                               | D10 proposal                                                             |
| `certificate({ userId, year })`                                            | same                                               | granted and paid out in the year, for the print view                     |

Changed: `worktime.upsertContract` (new fields, D9), `worktime.updateSettings`
(leave settings), `worktime.specialDays.list/add/delete` (D7; `addHoliday` and
`deleteHoliday` stay one release as wrappers), `attendance.addAbsence` (type
`vacation` creates a one-day leave), `attendance.history/calendarMonth` (days
through D3).

Abilities: `leave:approve`, `leave:manage:all` → orgadmin; `leave:manage:own`
and `holidays:manage` → solo (special days of a personal organisation live in
the profile).

## Project Structure

```text
drizzle/0006_leave.sql (+ meta)                     # D11 data copy included
src/lib/server/db/schema.ts                         # tables of the data model
src/lib/leave/dates.ts                              # day keys in UTC arithmetic (pure)
src/lib/leave/days.ts                               # D3 day cost (pure, relative imports)
src/lib/leave/entitlement.ts                        # D4 employments, entitlement, minimum (pure)
src/lib/leave/balance.ts                            # D5 ledger, carry-over chain (pure)
src/lib/leave/format.ts                             # client labels: working days, day counts
src/lib/server/leave.ts                             # loading for D3/D5, legacy read (D11), closure notices
src/lib/server/attendance.ts                        # D1, days via D3
src/lib/server/reminders.ts                         # carry-over reminders; missing time skips leave and closures
src/lib/server/trpc/routers/leave.ts                # router above
src/lib/server/trpc/routers/attendance.ts           # contracts D9, special days, settings
src/lib/permissions.ts, src/lib/notifications.ts    # abilities, notification types
src/lib/components/leave/LeaveDialog.svelte         # record / request with preview
src/lib/components/leave/LeaveBalanceCard.svelte    # balance with expandable lines
src/lib/components/leave/LeaveAccountDialog.svelte  # admin: override, adjustments, payout, certificate
src/lib/components/leave/SpecialDaysPanel.svelte    # settings/worktime and profile (solo)
src/lib/calendar-selection.ts                       # drag and Shift-click ranges over day cells
src/lib/components/calendar/CalendarWeek.svelte     # all-day row + menu
src/lib/components/calendar/CalendarMonth.svelte    # leave colours, selection, day menu
src/lib/components/calendar/CalendarYear.svelte     # new
src/lib/components/calendar/CalendarTeam.svelte     # new
src/routes/calendar/+page.svelte                    # views year and team, ?view=year|team
src/routes/leave/certificate/+page.svelte           # print view of the leave certificate
src/lib/components/WorkContractsPanel.svelte        # fields, read-only mode
src/routes/settings/worktime/+page.svelte           # section "Urlaub", "Besondere Tage"
src/routes/settings/users/+page.svelte              # contract fields, "Urlaubskonto"
src/routes/profile/+page.svelte                     # balance card; special days for solo
src/routes/+page.svelte                             # dashboard leave card
src/routes/attendance/+page.svelte                  # "Urlaub" opens the leave dialog
src/routes/+layout.svelte, src/lib/appstate.svelte.ts  # hosts LeaveDialog, openLeaveDialog
src/lib/i18n/messages/{de,en}.ts                    # leave.*, specialDays.*, notify.leave.*
e2e/leave-rules.spec.ts, e2e/leave.spec.ts, e2e/api.spec.ts
```

## Delivery

Each step is deployable on its own and leaves the suite green.

1. **US1** — D1 alone: balance fix, half holiday, totals; tests for every
   absence kind over a month.
2. **Foundation** — migration `0006`, `days.ts`, `entitlement.ts`, `balance.ts`
   with R1–R14, `leave.ts`, contract fields and D9, special days (settings,
   profile), leave settings, `leave.balance`, `leave.days`, balance card in
   profile; `setYear` and the adjustments as API (their dialog is step 5).
3. **US3/US4** — `leaves`, dialog, `leave.days`, month selection and menu, week
   all-day row, year view, attendance day through D3, closures in the balance.
4. **US5** — approval (D8), notifications, team view, dashboard card.
5. **US6** — employments, previous employer (D10), payout, certificate,
   carry-over deadline, reminders, admin leave account.

## Coverage

| Requirement    | Implementation                              | Test                                                     |
| -------------- | ------------------------------------------- | -------------------------------------------------------- |
| FR-001, FR-002 | D1                                          | api: month with each absence kind; leave: attendance day |
| FR-003, FR-006 | contract fields, `entitlement.ts` minimum   | leave-rules; api: upsertContract                         |
| FR-004, FR-005 | D4, `leave_years.override_days`             | leave-rules R1–R11; api: setYear                         |
| FR-007         | D5 ledger lines                             | api: balance                                             |
| FR-008, FR-009 | D3, `leave.preview`, LeaveDialog            | leave-rules R13, R14; leave: dialog                      |
| FR-010, FR-011 | calendar-selection, CalendarMonth/Week/Year | leave: month selection, week row, year view              |
| FR-012         | D3 (sickness takes the day)                 | leave-rules R14; api                                     |
| FR-013–FR-015  | D6, D7, SpecialDaysPanel, closure notice    | leave-rules R12; leave: closure                          |
| FR-016–FR-018  | D8, `leave.team`, CalendarTeam              | api: decide, own request, privacy; leave: approval       |
| FR-019–FR-021  | D4 employments, D10, certificate            | leave-rules R9–R11; api: proposePreviousEmployer         |
| FR-022         | D5 carry-over, D13 reminders                | api: carry-over; reminder dedupe                         |
| FR-023         | abilities, D9                               | api: permission matrix                                   |
