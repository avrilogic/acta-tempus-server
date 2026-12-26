# Tasks: Reports go to postgate instead of Gitea

**Input**: [plan.md](plan.md), [spec.md](spec.md),
[data-model.md](data-model.md), [contracts/postgate.md](contracts/postgate.md)

Tests are part of the feature (constitution V).

## Phase 1: Setup

- [x] T001 Schema and migration `drizzle/0012_postgate_reports.sql`: `agent_reports.postgate_ticket`, `postgate_number`, `postgate_deleted_at` + index; table `agent_report_updates`; job check with `append`
- [x] T002 [P] `src/lib/server/config.ts`: `postgate` = `{ url, key }` from `POSTGATE_URL` (trailing `/` removed), `POSTGATE_KEY`, or null; `assertConfig()` refuses a URL without http(s); `reportsGitea` removed
- [x] T003 [P] `playwright.config.ts`: `POSTGATE_URL=http://localhost:4199`, `POSTGATE_KEY=pgk_e2e` instead of `REPORTS_GITEA_*`

## Phase 2: Foundational

- [x] T004 [P] Pure rules `src/lib/agent/postgate.ts`: kind and source enums, `localStatus`, `issueNumber`, `repeatText` (≤ 20,000), `submitContext`, envelope `frame()` and `FrameReader`
- [x] T005 Client `src/lib/server/postgate.ts`: `PostgateError` with code, unary `call()`, `submitReport`, `appendToReport`, `pullUpdates`, `watchUpdates` (async iterator, idle timeout, abort)

## Phase 3: US1 + US2 — submit and append (P1)

- [x] T006 `src/lib/server/agent-reports-postgate.ts`: job runner (`create`, `append`, legacy dropped), error classes of FR-005, `flushDue`, `kickForward`, scheduler; `src/hooks.server.ts` imports it; `agent-reports-gitea.ts` deleted
- [x] T007 `src/lib/server/agent-reports.ts`: `enqueue` on `config.postgate`, `append` for a repeat (no `reopen`), repeat lookup skips deleted reports, `setReportStatus` local only, list and detail with postgate's number and `forwardConfigured`

## Phase 4: US3 — the feed (P1)

- [x] T008 Feed in `agent-reports-postgate.ts`: lock, cursor, `applyUpdate` (FR-007, FR-008), `pullAll`, watch loop with fallback, release on shutdown
- [x] T009 Notifications `agentReport.reply`, `agentReport.status` in `src/lib/notifications.ts` with texts; `listMine` and `getReport` return the updates
- [x] T010 UI: `AgentReportDetail.svelte` (postgate number, issue, updates, local-only hint), `MyAgentReports.svelte` (updates), `admin/agent-reports/+page.svelte` (forward column, intro), texts in `de.ts`/`en.ts`

## Phase 5: Tests and polish

- [x] T011 [P] `e2e/agent-report-rules.spec.ts`: the rules of T004
- [x] T012 `e2e/mcp.spec.ts`: fake postgate (Connect JSON, unary and stream, failing, lost answer, no stream), submit, screenshot, repeat, outage, lost answer, feed mapping, notifications, deletion and new report, cursor
- [x] T013 [P] `e2e/agent-reports.spec.ts`: pages without Gitea, updates under "Deine Meldungen"
- [x] T014 Docs: `docu/agent-bridge.md`, `docu/docker.md`, `docu/deploy/docker.md`, `docu/deploy/k3s.md`, Helm values and templates, `CLAUDE.md`, `CHANGELOG.md` + `CHANGELOG.de.md` (behaviour change), `specs/README.md`, a note in specs/014
- [x] T015 `npm run check`, `npm run lint`, migration drift, the e2e files of the reports; one manual run against a local postgate
