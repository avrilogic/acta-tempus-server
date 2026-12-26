# Tasks: Reports from agents (an issue channel over MCP)

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md),
[data-model.md](data-model.md), [contracts/](contracts/),
[quickstart.md](quickstart.md) · **Status**: built 2026-12-09 (US1–US5), not committed; T034 and T035 partly open (see below)

**Tests**: required by the constitution (V): every phase starts with its
tests, which fail until the phase is built.

**Organization**: by user story. `[P]` = different files, no dependency on an
open task of the same phase.

## Phase 1: Setup (schema, migration, config)

**Purpose**: what every story builds on.

- [x] T001 Schema in `src/lib/server/db/schema.ts` (data-model.md): table `agentReports` (`id` text PK, `number` serial unique, `kind text not null` with check "bug | idea | note", `title text not null` "≤ 120, one line, masked", `title_key text not null`, `text text not null` "≤ 4,000, masked", `tool text` "≤ 100", `arguments text` "≤ 16,000", `result text` "≤ 16,000", `status text not null default 'open'` with check "open | done | discarded", `note text` "≤ 2,000", `closed_at` epochMs, `closed_by → users (set null)`, `user_id → users (set null)`, `key_id → api_keys (set null)`, `org_id → organizations (set null)`, `person_name`, `org_name`, `key_name`, `key_prefix`, `client`, `app_version` (text not null), `count integer not null default 1`, `created_at`, `last_at` epochMs not null, `gitea_issue integer`, `gitea_url text`; indexes `(status, last_at)`, `(user_id, created_at)`, `(key_id, title_key)`, `(closed_at)`, `(gitea_issue)`); table `agentReportSends` (`id` text PK, `report_id → agent_reports (cascade)`, `key_id → api_keys (set null)`, `request_id text not null` "≤ 64", `at` epochMs not null, `repeat boolean not null`, `reopened boolean not null default false`, `text`, `tool`, `arguments`, `result` text null, `answer jsonb not null`; unique `(key_id, request_id)`, indexes `(key_id, at)`, `(report_id, at)`); table `agentReportJobs` (`id` bigserial PK mode number, `report_id → agent_reports (cascade)`, `action text not null` with check "create | comment | close | reopen", `body text`, `attempts integer not null default 0`, `next_at` epochMs not null, `last_error text`, `created_at` epochMs not null; indexes `(next_at)`, `(report_id, id)`)
- [x] T002 Generate `drizzle/0009_agent_reports.sql` with `npm run db:generate` (with the meta files), check it only creates, apply with `npm run db:migrate`, drift check
- [x] T003 [P] `src/lib/server/config.ts`: `mcpReportsPerDay` from `MCP_REPORTS_PER_DAY` (default 20); `reportsGitea` = `{ url, repo, token }` from `REPORTS_GITEA_URL` (trailing `/` removed), `REPORTS_GITEA_REPO` (`owner/name`), `REPORTS_GITEA_TOKEN`, or null unless all three are set; `assertConfig()` refuses a repo that is not `owner/name`
- [x] T004 [P] Platform switch: `agentReportsEnabled: boolean` (default false) in `PlatformSettings`, `PLATFORM_DEFAULTS` and `sanitize()` (`src/lib/server/platform-settings.ts`) and in `PlatformSettingsSchema` (`src/lib/schemas/platform.ts`); `e2e/mcp.spec.ts` `setMcp()` and every other caller of the `/admin/settings` action send the new field
- [x] T005 [P] `playwright.config.ts` web server env: `MCP_REPORTS_PER_DAY: '6'`, `REPORTS_GITEA_URL: 'http://localhost:4199'`, `REPORTS_GITEA_REPO: 'you/acta-tempus'`, `REPORTS_GITEA_TOKEN: 'e2e'`

**Checkpoint**: migration applies; `npm run check` green.

---

## Phase 2: Foundational (pure rules)

- [x] T006 Test `e2e/agent-report-rules.spec.ts` (no browser, `E2E_BASE_URL=http://localhost:1`): `checkReport` (kind unknown, title empty / 121 characters / with a line break, text empty / 4,001 characters, control characters in text or context refused with `invalid` naming the limit; line breaks and tabs fine; tool > 100 refused); `contextText` (string kept, object as JSON with two-space indent, undefined → null, 16,001 characters refused); `maskSecrets` (an `atk_` key → `atk_<lookup>_***`, `Bearer abc.def` → `Bearer ***`, `"authorization": "x"`, `token=…`, `"apiKey":"…"`, `password` masked; ordinary text untouched); `titleKey` (trim, collapsed whitespace, lower case); `reportMarkdown` (untrusted line, facts, fences one longer than the longest backtick or tilde run, at least four `~`, empty sections left out)
- [x] T007 `src/lib/agent/report.ts` (relative imports only): `REPORT_KINDS`, `LIMITS` (title 120, text 4,000, tool 100, context 16,000, note 2,000), `checkReport()`, `contextText()`, `maskSecrets()`, `titleKey()`, `reportMarkdown(report, labels)` per research R4/R6 and contracts/gitea.md; errors as `AgentRuleError('invalid', …, { limit })` from `./errors`

**Checkpoint**: T006 green.

---

## Phase 3: User Story 1 — The agent sends a quick report (P1) 🎯 MVP

**Goal**: `report_issue` on `/mcp` for every key while the switch is on.

**Independent Test**: send, retry, repeat over MCP; number back; stored with
the names (quickstart Q1, Q2, Q6).

### Tests for User Story 1

- [x] T008 [US1] `e2e/mcp.spec.ts`, describe "agent reports (specs/014)": switch off → `report_issue` not in `tools/list` and a call fails; on → listed for a read-only key and a describe key (sorted list); send over the 2026 client (clientInfo name `e2e-agent`) → `number`, `repeated: false`, `count: 1`; row in `agent_reports` with `person_name`, `org_name`, `key_name`, `key_prefix`, `client` `mcp/e2e-agent`, `app_version`; same `requestId` → identical answer, one row, one send; new `requestId`, same kind and title with other case and spacing → `repeated: true`, `count: 2`, send row with the new text; after closing it (SQL) a repeat reopens it (`reopened`); title of 121 characters → tool error `invalid`; a text containing the key itself → stored masked; the seventh send of one key in 24 hours → `limit` (e2e cap 6) while `whoami.limits.writesLeftToday` is unchanged; a 2025-era raw `tools/call` works the same; the instructions contain the report line only while the switch is on
- [x] T009 [P] [US1] `src/lib/server/agent-reports.ts`: `sendReport(principal, via, input)` — one transaction: `pg_advisory_xact_lock(hashtext('mcp-report:' || keyId))`; a send with `(key_id, request_id)` → its `answer`; count sends of the key in the last 24 hours ≥ `config.mcpReportsPerDay` → `AgentRuleError('limit', …, { limit })`; `checkReport` + `maskSecrets` + `contextText`; newest report of the key with kind and `title_key` → repeat (`count + 1`, `last_at`, reopen when closed: status `open`, clear `closed_at`/`closed_by`/`note`), else insert with `newId('rep')` and the names of the principal (person `firstName lastName`, org name, key name, `atk_<lookup>`, `via`, `APP_VERSION`); insert the send (`newId('rps')`) with the answer; return `{ ok, number, id, repeated, count, status, message }` with `message` from `p.t('mcp.report.sent' | 'mcp.report.repeated', …)`
- [x] T010 [US1] `src/lib/server/mcp/principal.ts` + `handler.ts`: `Principal.reports: boolean`, set by the handler from `getPlatformSettings().agentReportsEnabled`
- [x] T011 [US1] `src/lib/server/mcp/tools/report.ts`: `registerReportTool(server, p)` with the input schema and annotations of contracts/mcp.md (lengths by the rules, schema caps 1,000 / 20,000 / 200 / unknown JSON), body `run(p, …)` → `sendReport(p, viaFor(p, ctx), input)` → `answer()`; refusals as tool errors with `structuredContent`
- [x] T012 [US1] `src/lib/server/mcp/server.ts`: register `report_issue` when `p.reports`; instructions built per principal with the report line of contracts/mcp.md
- [x] T013 [P] [US1] i18n `src/lib/i18n/messages/de.ts` and `en.ts`: `mcp.report.sent`, `mcp.report.repeated`, `mcp.reason.limitReports`; use the latter for the cap refusal

**Checkpoint**: T008 green; reports exist only in the database.

---

## Phase 4: User Story 2 — The developer reads and handles reports (P1)

**Goal**: notification, admin page, switch in the settings.

**Independent Test**: two reports → two notifications for the superadmin →
list → detail → close with a note → open list shows one (quickstart Q3).

### Tests for User Story 2

- [x] T014 [P] [US2] `e2e/api.spec.ts`: `agentReports.list` (default open, status and kind filters, counts, newest first, `forward` state), `get` (sends oldest first, jobs, 404), `setStatus` (done with note sets `closed_at`/`closed_by`, open clears them; note > 2,000 refused), `remove`; each refused for a member and an org admin (403); `mine` returns only the caller's reports, without the note
- [x] T015 [P] [US2] `e2e/agent-reports.spec.ts` (browser): superadmin switches "Agenten-Meldungen" on `/admin/settings`; reports created over MCP appear on `/admin/agent-reports` (tile on `/admin` shows the open count, nav item); filters; detail shows text and the call as plain text (a `<b>` in the text stays literal), the repeat with its time; "Erledigt" with a note moves it to "Erledigt"; "Wieder öffnen"; "Als Markdown kopieren" puts `reportMarkdown` text on the clipboard; "Löschen" with confirm; the bell shows "Neue Agenten-Meldung #N"; a member gets 403 on `/admin/agent-reports`
- [x] T016 [P] [US2] `e2e/mcp.spec.ts` (014 block): a new report notifies every superadmin once (`agentReport.received`, link with `?report=`), a plain repeat does not, a reopening repeat does (`agentReport.reopened`)

### Implementation for User Story 2

- [x] T017 [US2] `src/lib/notifications.ts`: types `agentReport.received`, `agentReport.reopened`; `prefOf` → null for both; texts `notify.agentReport.*` in de/en
- [x] T018 [US2] `src/lib/server/agent-reports.ts`: after the commit of a new or reopened report, `notify(superadminIds, …, { link: '/admin/agent-reports?report=<id>', dedupeKey: 'agent-report:<sendId>' })` with `{ number, title, kind }`; `listReports`, `getReport`, `setReportStatus` (note ≤ 2,000), `removeReport`, `openReportCount`, all with explicit `orderBy`
- [x] T019 [US2] `src/lib/server/trpc/routers/agent-reports.ts` per contracts/trpc.md (valibot inputs, `procedureWith('admin:access')`, `mine` as `authedProcedure`) and register `agentReports` in `src/lib/server/trpc/router.ts`
- [x] T020 [US2] `src/routes/admin/agent-reports/+page.svelte` (tRPC queries, status tabs, kind filter, rows of contracts/ui.md, `?report=` opens the detail) and `src/lib/components/agent/AgentReportDetail.svelte` (dialog: facts, untrusted line, `<pre>` blocks, repeats, forward state, note field, actions, copy via `navigator.clipboard` with `reportMarkdown`, delete through `confirmDialog`); never `{@html}`
- [x] T021 [P] [US2] Navigation: `src/routes/+layout.svelte` admin section item and page meta `admin/agent-reports`; tile with the open count on `src/routes/admin/+page.svelte` (count from `src/routes/admin/+page.server.ts`)
- [x] T022 [P] [US2] Switch on `src/routes/admin/settings/+page.svelte` (`data-testid="agent-reports-enabled"`, hint of contracts/ui.md)
- [x] T023 [P] [US2] i18n de/en for the page, detail, tile, nav, switch (`agentReports.*`, `adminSettings.agentReports*`)

**Checkpoint**: T014–T016 green; the developer works without Gitea.

---

## Phase 5: User Story 3 — Reports reach the Gitea issue tracker (P2)

**Goal**: jobs forward reports and keep the issue state in step.

**Independent Test**: with the fake Gitea, a report becomes an issue; an
outage catches up; close/reopen/repeat reach the issue; an issue closed in
Gitea closes the report.

### Tests for User Story 3

- [x] T024 [US3] `e2e/mcp.spec.ts` (014 block) with a fake Gitea on port 4199 (`http.createServer` in `beforeAll`, records requests, answers labels, issues, comments, PATCH; a switch to answer 503): a report → labels created once, one issue `[Agent #N] title` with labels `agent-meldung` + kind, body with the untrusted line and fenced text, `gitea_issue`/`gitea_url` stored, no job left; `setStatus done` with a note → comment + PATCH closed; `open` → PATCH open + comment; a repeat → comment (and reopen when closed); Gitea answering 503 → the agent still gets its number, the job keeps `attempts`, `last_error`, `forward: 'failed'` in `list`; Gitea back, job due (SQL `next_at`) and another report sent → both issues exist, the first created once (also when the fake had created it before failing: adopted by the `[Agent #N]` prefix); an issue closed in the fake with `updated_at` now and the sync slot due (SQL) → after the next kick the report is `done` with note "In Gitea geschlossen" and no `close` job

### Implementation for User Story 3

- [x] T025 [US3] `src/lib/server/agent-reports.ts`: when `config.reportsGitea` is set, add jobs in the same transaction: `create` on a new report, `comment` on a repeat (body: "Erneut gemeldet (n×)" + `reportMarkdown` of the send), `reopen` when a repeat reopens, `close`/`reopen` on `setReportStatus` (body: status + note); after the commit call `kickForward()` (not awaited)
- [x] T026 [US3] `src/lib/server/agent-reports-gitea.ts`: Gitea client (`fetch`, `Authorization: token`, 10 s `AbortSignal.timeout`, errors with status and body excerpt); `ensureLabels()` (per-process cache of ids, creates missing labels with the colours of contracts/gitea.md); `runJobs(reportId)` under `pg_try_advisory_xact_lock(hashtext('agent-report:' || id))`, jobs in id order, stop at the first failure (`attempts + 1`, `next_at` = now + min(60, 2^(attempts)) minutes, `last_error` ≤ 500 characters), delete done jobs; `create` adopts an existing `[Agent #N]` issue on a retry; `flushDue()` runs the reports with due jobs (at most 20 per run, ordered)
- [x] T027 [US3] `src/lib/server/agent-reports-gitea.ts`: `syncClosedIfDue()` — claim the five-minute slot by a conditional upsert of `platform_settings` key `agentReports.giteaSync` (`{ at }`), list closed `agent-meldung` issues since the previous `at` minus ten minutes (≤ 5 pages of 50), mark matching open reports without pending jobs `done` with note "In Gitea geschlossen" and `closed_by` null
- [x] T028 [US3] Scheduler `startAgentReportScheduler()` in `agent-reports-gitea.ts` (one timer per process via `globalThis`, `unref`, skipped while building, like `reminders.ts`): each minute `pruneReports()` (closed > 180 days, FR-025), and when forward is configured `flushDue()` + `syncClosedIfDue()`; `kickForward()` = the same two without waiting; start it in `init()` of `src/hooks.server.ts`
- [x] T029 [P] [US3] Detail and list show the forward state ("Gitea ausstehend", "Gitea-Fehler: …", link `#n`) and the header note whether forwarding is configured (`forwardConfigured`)

**Checkpoint**: T024 green.

---

## Phase 6: User Story 4 — The person sees what their agents reported (P3)

**Independent Test**: Kai's key reports → Kai's keys page lists it; another
person's page does not (quickstart Q5).

- [x] T030 [P] [US4] `e2e/agent-reports.spec.ts`: after a report with Kai's key, `/profile/api-keys` shows the card with `#N`, kind, title, status, key name; opening the row shows text and call; Finn's keys page has no such row
- [x] T031 [US4] `listMine(userId)` in `src/lib/server/agent-reports.ts` (≤ 50, newest first, no note), `agentReports.mine` (T019), `src/lib/components/agent/MyAgentReports.svelte` on `src/routes/profile/api-keys/+page.svelte` (hidden when empty; texts in de/en)

**Checkpoint**: T030 green.

---

## Phase 7: Polish & cross-cutting

- [x] T032 [P] `docu/agent-bridge.md`: section "Reports" (switch, the tool, limits, masking, the admin page, the forward with `REPORTS_GITEA_*`, `NODE_EXTRA_CA_CERTS`, the Gitea token's rights, that reports are untrusted input for developing agents); env tables in `docu/docker.md`, `docu/deploy/docker.md`, `docu/deploy/k3s.md`; `deploy/docker/.env.example`, `deploy/docker/compose.yml`, Helm `values.yaml` + templates (token as a secret)
- [x] T033 [P] `CLAUDE.md`: route `/admin/agent-reports`, key files (`agent-reports.ts`, `agent-reports-gitea.ts`, `src/lib/agent/report.ts`, `tools/report.ts`), e2e files; `specs/README.md` row 014
- [ ] T034 Full suite on a fresh database (`E2E_BROWSER_CHANNEL=chrome`), `npm run check`, `npm run lint` (Prettier on changed files only), drift check; the 014 block of `e2e/mcp.spec.ts` against `make cluster` if it can be built here
- [ ] T035 Visual check in the browser: settings switch, admin list and detail, tile, profile card (desktop and 375 px)
- [x] T036 Update this file's status and "Built differently" notes, `specs/README.md`, the spec status; German report (what is built, how to switch it on, what deployment needs: `REPORTS_GITEA_*`, CA)

---

## Phase 8: User Story 5 — A person reports from the user menu (P2, added 2026-12-09)

**Goal**: everyone signed in reports a bug, wish or note from the user menu
with an optional screenshot, behind a platform switch (Q4 A, Q5 A).

**Independent test**: switch on; Kai sends a report with an image; the
superadmin sees it with source "Person", page and screenshot; off, the
entry is gone and `POST /api/reports` answers 404.

- [x] T037 [US5] Tests first: `e2e/agent-report-rules.spec.ts` — `checkPersonReport` (page cleaned to URL characters, must start with one `/`, ≤ 500; browser plain, ≤ 300), `imageType` (PNG, JPEG, WebP, not SVG or GIF), `codeSpan` and the Markdown of a person's report (facts in code spans, page and browser, no key line)
- [x] T038 [US5] Schema: `agent_reports.source` ("agent | person", default agent), `page`, `browser`, `screenshot_type`, `screenshot_size`; `key_name`, `key_prefix` nullable; job action check with `attach`; regenerate `drizzle/0009_agent_reports.sql` (not applied outside test databases)
- [x] T039 [P] [US5] Platform switch `personReportsEnabled` (default false) in `platform-settings.ts`, `schemas/platform.ts`, every caller of the `/admin/settings` action in e2e
- [x] T040 [P] [US5] `src/lib/agent/report.ts`: `REPORT_SOURCES`, `PERSON_REPORTS_PER_DAY` (20), `REPORT_LIMITS.screenshot` (5 MB), `cleanPage`, `cleanBrowser`, `checkPersonReport`, `imageType`, `codeSpan`; `ReportDoc` with source, page, browser; names, client and key in code spans; the untrusted line names the source
- [x] T041 [US5] `src/lib/server/agent-reports.ts`: `sendPersonReport(user, input, screenshot)` (lock per person, 20 in 24 h, image to `storage` before the insert and removed if it fails, jobs `create` + `attach`, notification, kick); `reportScreenshot(id)`; `removeReport` and `pruneReports` delete images; list, detail and `mine` carry source, page, browser, screenshot
- [x] T042 [US5] `src/routes/api/reports/+server.ts` (POST) and `src/routes/api/reports/[id]/screenshot/+server.ts` (GET) per contracts/http.md; `reportScreenshotKey` in `uploads.ts`
- [x] T043 [US5] Gitea: labels `meldung`, `agent`, `person`; title `[Meldung #N]`; job `attach` (asset upload, body with the image); multipart in the client
- [x] T044 [US5] `src/lib/components/report/ReportDialog.svelte` (contracts/ui.md: kind, title, text, capture, paste, file, preview, remove, send); `UserMenu.svelte` entry "Fehler melden" when on; the layout hosts the dialog; root layout load gives `personReportsEnabled`
- [x] T045 [P] [US5] Admin: settings card "Meldungen an die Entwickler" with both switches; list and detail with source, page, browser, screenshot; texts "Meldungen" instead of "Agenten-Meldungen" (nav, title, tile, notifications)
- [x] T046 [P] [US5] "Deine Meldungen" moves to `/profile`, rows of both sources, the screenshot as a link
- [x] T047 [US5] i18n de/en: `report.*`, `adminSettings.personReports*`, renamed `agentReports.*` texts
- [x] T048 [US5] `e2e/api.spec.ts`: `POST /api/reports` off → 404, on → number; invalid → 400; SVG as image → 400; > 5 MB → 413; 21st in 24 h → 429; screenshot for the sender and superadmin, 404 for another member; delete removes the file
- [x] T049 [US5] `e2e/mcp.spec.ts` (014 Gitea block): a person's report with an image becomes `[Meldung #N]` with labels `meldung`, `fehler`, `person`, the asset uploaded and the body patched; agent issues carry `agent`
- [x] T050 [US5] `e2e/agent-reports.spec.ts`: no menu entry while off; on: Kai sends with a chosen image (preview, remove, choose again), toast with the number; the superadmin sees "Person", page and the loaded image; Kai's "Deine Meldungen" on `/profile`

### Built differently / open (2026-12-09)

- `agent_reports.org_name` is nullable too (a platform superadmin without an
  organisation can report); `APP_VERSION` moved to `src/lib/server/version.ts`
  (the reports module would otherwise import the MCP server: a cycle).
- The "Gitea" test of `e2e/mcp.spec.ts` nudged the forward with a seventh
  report of one key, which the e2e cap (`MCP_REPORTS_PER_DAY=6`) refuses; it
  passed only when the minute timer fired in time. It now nudges with a note
  on another report (5 of 5 runs green).
- T034: the full suite ran before US5 (183 of 185; the two failures were this
  test and a flake of `agent.spec.ts` that passed alone); after US5 the 013
  and 014 tests ran (32 of 32), not the whole suite again.
- T035: the dialog of US5 is not checked visually; "Bildschirm aufnehmen"
  (`getDisplayMedia`) has no automated test (choosing and pasting have).

---

## Dependencies & execution order

- **Setup (T001–T005)** → **Foundational (T006–T007)** → stories.
- **US1** first: every other story needs stored reports.
- **US2** after US1. **US3** after US1 (jobs are written by `sendReport`
  and `setReportStatus`, so after T018 for the status part). **US4** after
  US1, independent of US2/US3 except the router file of T019.
- **Polish** last.

## Parallel examples

- Setup: T003, T004, T005 beside T001–T002.
- US1: T009 and T013 in parallel; T010 → T011 → T012.
- US2: tests T014–T016 in parallel; T021–T023 beside T020.
- US3 and US4 can proceed side by side once US2's router exists.

## Implementation strategy

1. **MVP = Setup + Foundational + US1 + US2**: agents report, the superadmin reads and
   handles reports in the admin area.
2. Then US3 (Gitea), which needs the deployment to set `REPORTS_GITEA_*`.
3. Then US4 (the person's view).
4. Deploy with the switch off; the platform admin switches it on.
