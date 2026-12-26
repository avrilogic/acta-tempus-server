# Implementation Plan: Reports go to postgate instead of Gitea

**Branch**: `016-postgate-reports` (worktree branch) | **Date**: 2026-12-11 | **Spec**: [spec.md](spec.md)

**Input**: [spec.md](spec.md), `postgate/docu/integration.md` (section
"ActaTempus"), `postgate/proto/postgate/v1/report.proto` and `common.proto`.

## Summary

The outbox of specs/014 stays (`agent_report_jobs`, per-report advisory lock,
jobs in order, back-off); its target changes from Gitea to postgate:

1. **Client** `src/lib/server/postgate.ts`: the Connect protocol with JSON by
   hand over `fetch` (unary calls and the server stream of `WatchUpdates`),
   no generated code and no new dependency. Errors carry the Connect code.
2. **Jobs** in `src/lib/server/agent-reports-postgate.ts` (replaces
   `agent-reports-gitea.ts`): `create` → `SubmitReport`, the new `append` →
   `AppendToReport`; jobs of the Gitea forward (`attach`, `comment`, `close`,
   `reopen`) are dropped when met. The superadmin's status changes stay in
   ActaTempus and queue nothing.
3. **Feed** in the same module: one consumer per installation (session
   advisory lock on a pooled connection held while consuming), `WatchUpdates`
   from the cursor, `PullUpdates` as the fallback each minute; each update is
   applied in a transaction that moves the cursor forward by compare and
   swap, so a second reader skips it.
4. **Data**: `agent_reports` gets `postgate_ticket`, `postgate_number`,
   `postgate_deleted_at`; new table `agent_report_updates`; the job check
   gains `append`. Expand only: the previous release ignores the new columns
   and never queues `append`.
5. **UI**: postgate's number, the issue link and the updates in the
   superadmin's detail, the updates under "Deine Meldungen", two new
   notification types for the reporter, texts without Gitea.

## Technical Context

**Language/Version**: TypeScript, Node 22 (as deployed)

**Primary Dependencies**: SvelteKit 2, Svelte 5 runes, tRPC v11, Drizzle ORM
on `pg`. No new dependency: Connect's JSON wire format is a POST per unary
call and a length-prefixed envelope per stream message, simpler to write
than to generate (research below).

**Storage**: PostgreSQL (migration `0012_postgate_reports`).

**Testing**: Playwright e2e (`e2e/mcp.spec.ts` 014/016 block with a fake
postgate on :4199 that speaks the Connect JSON protocol, unary and
streaming; `e2e/agent-report-rules.spec.ts` for the pure rules;
`e2e/agent-reports.spec.ts` for the pages), plus one manual run against a
local postgate.

**Constraints**: several stateless replicas (one feed consumer, idempotent
updates), rolling updates (expand only), no secrets in logs.

## Constitution Check

- I German UI, English paths: texts in `de.ts`/`en.ts`, no new route.
- II Stateless replicas: cursor and lock in PostgreSQL, nothing in memory
  that must survive; a dead pod releases the lock with its connection.
- III One write path: reports keep theirs (`agent-reports.ts`); updates are
  written only by the feed.
- IV Migrations expand → contract: new columns nullable, the check gains a
  value; nothing dropped (the Gitea columns stay for the old reports).
- V Tests with the feature: fake postgate, pure-rule tests.

## Research

- **R1 Hand-written Connect JSON.** Unary: `POST <url>/postgate.v1.ReportService/<Method>`,
  `Content-Type: application/json`, `Connect-Protocol-Version: 1`; an error
  is a non-200 answer with `{code, message}`. Server stream: `Content-Type:
application/connect+json`, request and every response message framed as
  1 flag byte + 4-byte big-endian length + JSON; the last frame has flag
  `0x02` and carries `{error?, metadata?}`. protojson: enums by name
  (`KIND_BUG`), `bytes` as base64, `int64` as a string (numbers accepted),
  timestamps RFC 3339. Rejected: `@connectrpc/connect` + generated code
  (three dependencies and a `buf` step for five calls).
- **R2 Idempotency.** postgate hashes the whole request: a retry must be the
  same bytes. The submission is built only from the stored report and the
  stored screenshot, never from mutable state such as the count.
  `request_id` = report id (`rep-<uuid>`, 40 characters); an append uses
  `<report id>/<job id>` (≤ 64).
- **R3 One consumer.** `pg_try_advisory_lock` on a client checked out of the
  pool and kept while consuming; released on shutdown or when the
  connection errors. Two consumers are harmless anyway (R4), so a lost lock
  needs no fencing.
- **R4 Apply once.** `update platform_settings set value = {seq} where key
= 'agentReports.postgateCursor' and seq < <update seq>` in the update's
  transaction; no row → already applied. Notifications use the dedupe key
  `agent-report-update:<report>:<seq>`.
- **R5 Status sent back.** postgate has no call for a tool to set a status.
  The superadmin's buttons stay local; a reporter's repeat reopens the
  ticket through `AppendToReport`.
- **R6 Deleted tickets.** A repeat of a report deleted in postgate starts a
  new report (the repeat lookup skips deleted ones), so it gets a new
  ticket instead of an append that would answer `not_found`.

## Project Structure

```text
src/lib/agent/postgate.ts               # pure: enums, status map, append text, issue number, envelope frames
src/lib/server/postgate.ts              # Connect JSON client: submit, append, pull, watch
src/lib/server/agent-reports-postgate.ts # jobs, feed consumer, scheduler (replaces agent-reports-gitea.ts)
src/lib/server/agent-reports.ts         # enqueue create/append, local status, updates in get/listMine
src/lib/server/config.ts                # postgate instead of reportsGitea
src/lib/server/db/schema.ts             # columns, agent_report_updates, job check
drizzle/0012_postgate_reports.sql
src/lib/notifications.ts                # agentReport.reply, agentReport.status
src/lib/components/agent/AgentReportDetail.svelte, MyAgentReports.svelte
src/routes/admin/agent-reports/+page.svelte
src/lib/i18n/messages/{de,en}.ts
e2e/mcp.spec.ts, e2e/agent-report-rules.spec.ts, e2e/agent-reports.spec.ts, playwright.config.ts
docu/agent-bridge.md, docu/docker.md, docu/deploy/{docker,k3s}.md, deploy/helm, CLAUDE.md, CHANGELOG*.md
```
