# Tasks: A new engine under the same interface

## Phase 1: the whole backend in Rust

- [x] T001 Baseline measured (spec, Context)
- [x] T002 Workspace, configuration, pool, migrations in Drizzle's table, zone, errors, events over PostgreSQL, counters (migration 0015)
- [x] T003 Server: sessions of the old backend, access table, probes, same-origin check, pass-on to Node
- [x] T004 Converter between messages and plain objects, the API tests against either backend (`E2E_API=connect`)
- [x] T005 Rules: leave, working time, organisation
- [x] T006 Rules: agents, master data, changelog, redirect, texts
- [x] T007 Platform: storage, notifications, platform settings, test database
- [x] T008 Accounts and administration
- [x] T009 Entries, timer, live stream, master data; calls for what the pages show
- [x] T010 Holidays, leave, leave account, reminders
- [x] T011 Attendance, recording modes, models, contracts, special days
- [x] T012 API keys and `/mcp`
- [x] T013 Agent reports and postgate
- [x] T014 Documents, screenshots, logo, exports, a person's report
- [x] T015 Sign-up, onboarding, demo seed
- [x] T016 The API tests against the new backend, same expectations
- [x] T017 Old and new side by side on one database: locks hold, nothing booked twice

## Phase 2: the static app

(T020–T022 and T030–T033 of the first version went with the mixed state.)

- [x] T020 Compared with the starter template, contract and generated code laid out like there
- [x] T021 Connect in binary form on both sides
- [x] T022 The frame: SvelteKit 3, static, sign-in, calls per area, forms, live events, refresh
- [x] T023 Dashboard, week, calendar with entries, entry and timer dialogs
- [x] T024 Projects, customers, activities, reports, team, notifications, changelog
- [x] T025 Leave: calendar, dialogs, certificate, holidays
- [x] T026 Sign-up, invitations, profile, organisation, administration
- [x] T027 Documents, screenshots, API keys, reports to the developers
- [x] T028 Working time: clock, attendance, recording modes, models, contracts
- [x] T029 No native select left (`ui/select` everywhere)

## Phase 3: one program

- [x] T030 The program serves the app; German addresses still lead on
- [x] T031 Migrations with sqlx, a database of 0.3 is taken over
- [x] T032 `src/`, Drizzle, tRPC and Valkey go; the tests move to `webui/`
- [x] T033 The browser tests against the finished program
- [x] T034 Measured against SC-001, SC-002 and SC-003
- [x] T035 Image, Compose, Helm chart, workflows
- [x] T036 The architecture as a test
- [x] T037 Constitution, CLAUDE.md, docu, changelog
