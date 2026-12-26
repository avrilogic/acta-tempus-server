# Implementation Plan: Reports from agents (an issue channel over MCP)

**Branch**: `014-agent-reports` (on `main`) | **Date**: 2026-12-09 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/014-agent-reports/spec.md`
(clarified 2026-12-09: Q1 A, Q2 A, Q3 A; US5 added the same day: Q4 A, Q5 A)

## Summary

The MCP service of 013 gets one more tool, `report_issue`: any key may send a
report (kind Fehler/Wunsch/Hinweis, title, text, optionally the tool call and
the answer it got) while the superadmin has switched "Agenten-Meldungen" on.
The report is stored in PostgreSQL before the agent gets its number; secrets
are masked, retries with the same request id return the first answer, a
repeat of the same title by the same key counts on the existing report, and
each key may send 20 a day apart from its write budget.

The superadmin is notified and handles reports on a new admin page
(`/admin/agent-reports`: filter, detail, close with a note, reopen, copy as
Markdown, delete). When the deployment sets `REPORTS_GITEA_*`, an outbox of
jobs forwards each report as an issue to the Gitea repository and keeps
its state in step (comment on repeat, close, reopen); an issue closed in
Gitea closes its report. Every person sees the reports their keys sent on the
keys page.

## Technical Context

**Language/Version**: TypeScript 6, Node 22 (as deployed)

**Primary Dependencies**: as 013 — SvelteKit 2, Svelte 5 runes, tRPC v11,
Drizzle on `pg`, `@modelcontextprotocol/server` 2.5.0, `zod` 4 for tool
schemas, shadcn-svelte. No new dependency: Gitea is called with `fetch`.

**Storage**: PostgreSQL; migration `0009_agent_reports.sql` adds
`agent_reports`, `agent_report_sends`, `agent_report_jobs`
([data-model.md](data-model.md)); platform setting `agentReportsEnabled` and
the slot row `agentReports.giteaSync` in `platform_settings`. No Valkey.

**Testing**: Playwright: `e2e/agent-report-rules.spec.ts` (pure rules, no
browser), a 014 block in `e2e/mcp.spec.ts` with a fake Gitea on port 4199
(both protocol eras, forward, outage, sync), `e2e/api.spec.ts` for
`agentReports.*`, `e2e/agent-reports.spec.ts` in the browser.

**Target Platform**: as 013: Linux containers, ≥ 2 replicas; Gitea reached
from the app's network (LAN host, internal CA through
`NODE_EXTRA_CA_CERTS`).

**Project Type**: web application (one SvelteKit package).

**Performance Goals**: `report_issue` answers in under 300 ms at p95 and
never waits for Gitea (SC-001).

**Constraints**: title ≤ 120, text ≤ 4,000, arguments and result ≤ 16,000
characters each (inside the 256 KiB body of 013); 20 reports per key in 24
hours; forward retries back off to one try per hour; expand-only migration.

**Scale/Scope**: a few reports a day; one tool, one admin page, one card on
the keys page, one switch, two notification types, one background job.

## Constitution Check

_GATE: Must pass before Phase 0 research. Re-check after Phase 1 design._

| Principle                               | How this plan meets it                                                                                                                                                                                                                                                                                                                                             |
| --------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **I. Replicas are stateless**           | Reports, sends, jobs and the sync slot live in PostgreSQL. Each report's jobs run under a transaction-scoped advisory lock, so two pods never send the same job; the five-minute Gitea sync is claimed with a conditional upsert (like the holiday slot). Only Gitea's label ids are cached in a process; losing them costs one lookup. Settings through `config`. |
| **II. Access is decided on the server** | The tool acts with the key's principal (013) and touches only the report tables. `agentReports.*` uses `procedureWith('admin:access')`; `mine` filters by the caller's user id. The platform switch is a field of the existing `/admin/settings` form (`WRITE_GUARDS` `/admin`). Org admins get nothing (FR-024).                                                  |
| **III. Bookings are never lost**        | No time entry is read or written. Reports are not bookings: they cascade to their sends and jobs and are deleted by the developer or after 180 days closed. Migration `0009` only adds tables.                                                                                                                                                                     |
| **IV. Time is unambiguous**             | Every instant is epoch ms in `bigint` (`epochMs()`); the issue body shows local time of the server's `TZ`.                                                                                                                                                                                                                                                         |
| **V. Every user flow has a test**       | MCP, router, rules and browser flows each get tests (Testing above); the job claim and the sync slot run against `make cluster` with the fake Gitea. `check`, `lint`, drift check green.                                                                                                                                                                           |
| **VI. German interface, English code**  | UI through `i18n.t()` (de/en); tool name, description and instruction line in English; server messages for the agent through the person's translator; ids via `newId()`; every list query ordered.                                                                                                                                                                 |

No violation. Re-checked after Phase 1: unchanged. Untrusted text is a new
concern without a principle of its own; contracts/ui.md and
contracts/gitea.md keep it plain text and fenced (research R6).

## Project Structure

### Documentation (this feature)

```text
specs/014-agent-reports/
├── spec.md, plan.md, research.md (R1–R8), data-model.md, quickstart.md
├── contracts/mcp.md     # report_issue
├── contracts/trpc.md    # agentReports.*
├── contracts/gitea.md   # forward calls, issue body
├── contracts/ui.md      # switch, admin page, profile card, notifications
├── checklists/requirements.md
└── tasks.md
```

### Source Code (repository root)

```text
drizzle/0009_agent_reports.sql          # three tables

src/lib/agent/report.ts                 # pure: checkReport, contextText, maskSecrets, titleKey, reportMarkdown

src/lib/server/
├── agent-reports.ts                    # sendReport (lock, retry, cap, repeat, store, notify, enqueue), list/get/setStatus/remove/mine, prune
├── agent-reports-gitea.ts              # Gitea client, job runner, close sync, scheduler (minute tick + kick)
├── mcp/tools/report.ts                 # report_issue
├── mcp/server.ts                       # register when p.reports; instruction line
├── mcp/handler.ts, mcp/principal.ts    # reports flag from the platform setting
├── trpc/routers/agent-reports.ts       # agentReports.*; router.ts registers it
├── platform-settings.ts                # + agentReportsEnabled
├── config.ts                           # + MCP_REPORTS_PER_DAY, REPORTS_GITEA_*
└── db/schema.ts                        # + agentReports, agentReportSends, agentReportJobs

src/lib/notifications.ts                # + agentReport.received / .reopened
src/lib/schemas/platform.ts             # + agentReportsEnabled
src/lib/i18n/messages/{de,en}.ts        # texts
src/lib/components/agent/
├── AgentReportDetail.svelte            # detail dialog (admin)
└── MyAgentReports.svelte               # card on the keys page

src/routes/
├── admin/agent-reports/+page.svelte    # list, filters, detail (tRPC)
├── admin/+page.svelte, +page.server.ts # tile "Agenten-Meldungen" with the open count
├── admin/settings/+page.svelte         # switch
├── profile/api-keys/+page.svelte       # card
└── +layout.svelte                      # nav item, page meta

src/hooks.server.ts                     # start the report scheduler

e2e/agent-report-rules.spec.ts, e2e/mcp.spec.ts (+), e2e/api.spec.ts (+), e2e/agent-reports.spec.ts
playwright.config.ts                    # e2e env: MCP_REPORTS_PER_DAY, REPORTS_GITEA_*
docu/agent-bridge.md (+ section), docu/docker.md, docu/deploy/{docker,k3s}.md, deploy/ (env, Helm values + secret)
CLAUDE.md                               # route, key files, e2e files
```

**Structure Decision**: as 013. The domain module `agent-reports.ts` is used
by the MCP tool and the tRPC router alike; the Gitea forward is a separate
module so the report path never imports network code; the pure rules sit in
`src/lib/agent/` next to 013's.

## Phases (for tasks.md)

1. **Foundation**: schema + migration, config, platform switch, pure rules
   with their tests.
2. **US1 (P1)**: `sendReport`, tool `report_issue`, instruction line,
   principal flag; MCP tests.
3. **US2 (P1)**: notifications, `agentReports.*` router, admin page, tile,
   nav, settings switch; api and browser tests.
4. **US3 (P2)**: jobs, Gitea client, runner, close sync, scheduler; tests
   with the fake Gitea.
5. **US4 (P3)**: `mine`, card on the keys page; tests.
6. **Polish**: docs and deployment variables, CLAUDE.md, cluster run,
   check/lint/drift, report.
7. **US5 (P2, added 2026-12-09)**: people report from the user menu.
   - Same table `agent_reports` (the name stays: not worth a rename of a
     table, a router and a component folder; the UI says "Meldungen"), new
     columns `source` (`agent` | `person`), `page`, `browser`,
     `screenshot_type`, `screenshot_size`; `key_name`, `key_prefix` become
     nullable; job action `attach`. Migration 0009 is regenerated (not
     applied anywhere outside test databases yet).
   - Upload as multipart to `POST /api/reports` (a file body, so an HTTP
     endpoint, not tRPC; contracts/http.md), the image under
     `reports/<id>` in `storage` (fs or s3, shared by all replicas);
     `GET /api/reports/[id]/screenshot` for superadmins and the sender.
   - Pure rules in `src/lib/agent/report.ts`: `checkPersonReport`
     (page and browser cleaned to URL and plain characters), `imageType`
     (PNG/JPEG/WebP by their bytes; never SVG), `codeSpan` for names in
     Markdown (no mentions, no formatting).
   - Screenshot in the browser: `getDisplayMedia` with `preferCurrentTab`
     (one frame to a canvas, JPEG 0.85, tracks stopped at once), paste
     (`ClipboardEvent`), file input; the dialog hides while the browser
     asks. Nothing new to install.
   - Gitea: marker label `meldung`, source labels `agent`/`person`, title
     `[Meldung #N]`; job `attach` uploads the image
     (`POST …/issues/{n}/assets`) and appends it to the issue body.

## Complexity Tracking

| Addition                             | Why Needed                                                                                              | Simpler Alternative Rejected Because                                                                                     |
| ------------------------------------ | ------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| An outbox table and a background job | FR-020/026: a report answered with a number must reach Gitea after an outage, without the agent waiting | Calling Gitea in the tool makes the agent wait and loses the forward when Gitea is down; a queue service is not deployed |
| A sends table besides `mcp_requests` | FR-006: reports must not use the key's write budget; the rows are also the repeat history (FR-005)      | Filtering `mcp_requests` by tool couples two features and its seven-day pruning would drop the occurrences               |
