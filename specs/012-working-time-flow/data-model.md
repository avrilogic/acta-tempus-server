# Data Model: Working time and task timer as one flow

One additive migration, `drizzle/0007_working_time.sql` (generated with
`npm run db:generate`, data rows added by hand as in `0006`). Nothing is
dropped or renamed; the previous release keeps working against the new schema
(constitution III, expand → contract).

## Changed table

```text
active_timers   + segments jsonb not null default '[]'
                    -- finished run segments [[startMs, endMs], …], appended by pause (R2)
                + undo jsonb
                    -- set by timer.switch, cleared by every other change (R3):
                    -- { until, previous: { projectId, activityId, description, billable, state,
                    --   startedAt, segmentStartedAt, accumulatedMs, segments },
                    --   entries: [{ id, projectId, activityId, startedAt, durationSec,
                    --   description, billable }] }
```

Invariant while the new code writes: `accumulatedMs = Σ (end − start)` over
`segments`. When it does not hold (a pause on a pod of the previous release),
booking writes one entry as today (R2).

## New tables

```text
work_models       id text pk                          -- newId('wm')
                  org_id → organizations (cascade)
                  name text not null                  -- "Fertigung", "Entwicklung"
                  weekly_hours double precision       -- contract defaults; null = organisation's
                  work_days text                      -- JSON ISO weekdays; null = organisation's
                  leave_days double precision         -- null = organisation's default_leave_days
                  created_by → users (set null), created_at bigint, updated_at bigint
                  unique (org_id, lower(name))

recording_modes   id text pk                          -- newId('rm')
                  org_id → organizations (cascade)
                  model_id → work_models (cascade)    -- null = the organisation's default
                  valid_from day not null
                  mode text not null                  -- entries | clock
                  created_by → users (set null), created_at bigint
                  unique (org_id, valid_from) where model_id is null
                  unique (model_id, valid_from) where model_id is not null
                  check (mode in ('entries', 'clock'))

work_assignments  id text pk                          -- newId('wa')
                  org_id → organizations (cascade)
                  user_id → users (cascade)
                  valid_from day not null
                  model_id → work_models (restrict)   -- null = no model from this day
                  mode text                           -- null = follow the model / the default
                  created_by → users (set null), created_at bigint
                  unique (org_id, user_id, valid_from)
                  index (org_id, model_id)
                  check (mode is null or mode in ('entries', 'clock'))
```

`valid_from` columns are `day()` like `leaves.date_from` and are compared by
`dateKey()` in the server's `TZ`, never by instant (constitution IV, R5).

A model with assignment rows cannot be deleted (`restrict`); the router says
how many people still use it. Deleting an organisation cascades into all three
tables; deleting a user cascades into their assignments.

## Data rows in `0007`

For every existing organisation (R5):

```text
recording_modes (id 'rm_legacy_<org>',  org_id, model_id null, valid_from to_timestamp(0), mode 'clock')
recording_modes (id 'rm_rollout_<org>', org_id, model_id null, valid_from now(),           mode 'entries')
```

Organisations created later have no rows and resolve to `entries`.

## Demo seed (`src/lib/server/db/seed.ts`)

On an empty database, the demo team organisation gets the models
"Entwicklung" (entries, 40 h, Mon–Fri, 30 leave days) and "Werkstatt" (clock,
38.5 h, Mon–Fri, 28 leave days). `u-kai`, `u-mira`, `u-lina` are assigned to
"Entwicklung", `u-finn` to "Werkstatt", each from the first contract day, so
e2e tests have a person in each mode without setting it up.

## Derived values (not stored)

### Mode of a day — `src/lib/worktime/mode.ts`

```text
resolveMode(dayKey, { assignments, modelModes, orgModes }) →
  { mode: 'entries' | 'clock', source: 'person' | 'model' | 'organisation' | 'default',
    modelId: string | null }
```

Order of R4: own mode of the person's row → model's mode row → organisation's
mode row → `entries`. Rows are sorted by `valid_from`; the latest one on or
before the day wins.

### Working day — `src/lib/worktime/day.ts`

```text
workingDay({ dayStart, dayEnd, intervals, otherSec, mode, timerStartedBeforeDay }) →
  { blocks: [startMs, endMs][], firstStart, lastEnd, workedSec, breakSec,
    hints: ('break' | 'continuous' | 'openTimer' | 'projectsOverPresence')[] }
```

Rules (R6): union of intervals clipped to `[dayStart, dayEnd)`; `breakSec =
(lastEnd − firstStart) − workedSec`; for the hints only gaps ≥ 15 min count;
`break` when worked > 6 h with < 30 min or > 9 h with < 45 min of counting
breaks; `continuous` when a stretch without a counting break exceeds 6 h;
`projectsOverPresence` in the clock mode when `otherSec` (entries) > worked.

### `AttendanceDay` (`src/lib/types.ts`), extended

```text
existing   date, records, absence, isWorkDay, isEmployed, targetSec, creditSec,
           actualSec, saldoSec
new        mode: 'entries' | 'clock'
           modeSource: 'person' | 'model' | 'organisation' | 'default'
           modelName: string | null
           presenceSec      -- from attendance records
           entriesSec       -- union of project entries (+ running timer today)
           blocks, firstStart, lastEnd, breakSec, hints   -- from workingDay()
```

`actualSec` is `entriesSec` in the entries mode and `presenceSec` in the clock
mode; `saldoSec = actualSec + creditSec − targetSec` as in specs/010 D1.

### Timer segments — `src/lib/worktime/segments.ts`

```text
bookingSegments(timer, endAt) → [startMs, endMs][]   -- finished + running, ≥ 1 s each;
                                                      -- one segment when Σ ≠ accumulatedMs
switchInstant(timer, now) → ms                       -- R1: whole seconds after the segment start
shiftSegments(timer, newStart, now) → { startedAt, segmentStartedAt, accumulatedMs, segments }
                                                      -- R2; throws when newStart is after the
                                                      -- end of the first finished segment
```

### Contract defaults — `src/lib/worktime/contract-defaults.ts`

```text
contractDefaults({ validFromKey, assignments, models, contracts, org }) →
  { weeklyHours, workDays, leaveDays, source: 'model' | 'contract' | 'organisation' }
```

Rule of R12.

## State transitions of the timer row

```text
            start                switch (R1)                 stop / clock-out
   (none) ────────▶ running ───────────────────▶ running' ───────────────────▶ (none)
                     │  ▲      books segments,     │ undo set                  books segments
               pause │  │ resume                  │
                     ▼  │                         │ undoSwitch (R3, ≤ 120 s, entries unchanged)
                    paused ──── switch ───▶ running'  ◀─── restores previous row, deletes entries
```

Every transition increments `version`; every transition except `switch`
clears `undo`.
