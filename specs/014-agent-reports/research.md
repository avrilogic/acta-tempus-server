# Research: Reports from agents

Decisions for [plan.md](plan.md). The spec has no open questions (Q1–Q3: A,
A, A); these settle how.

## R1 One more tool on `/mcp`, switched by the platform

- **Decision**: a tool `report_issue` on the existing service, registered in
  `buildServer` when the platform setting `agentReportsEnabled` is on (read
  by the handler with `mcpEnabled`, passed on the principal as `reports`).
  Every key gets it, whatever its rights (Q2). The instructions get one more
  line only while it is on.
- **Rationale**: an agent connected for time tracking can report without a
  second connection; the gates, keys, limits and both protocol eras of 013
  apply unchanged. An unregistered tool is refused by the SDK, so "not
  listed" and "direct call refused" (FR-010) are one mechanism, as for the
  rights in 013.
- **Alternatives**: a second endpoint `/mcp/dev` (a second connection to set
  up, same gates twice); a right on the key (Q2 B, not chosen).

## R2 Idempotency and the daily cap without `mcp_requests`

- **Decision**: a table `agent_report_sends`, one row per accepted call, with
  a unique `(key_id, request_id)` and the answer as `result`. The call runs
  in one transaction under the advisory lock `mcp-report:<keyId>`: a known
  request id returns the stored answer; otherwise the rows of the last 24
  hours are counted against `MCP_REPORTS_PER_DAY` (default 20), then the
  report is stored or counted as a repeat.
- **Rationale**: `once()` (013 R7) stores into `mcp_requests`, whose rows
  are the key's write budget (500 per day): reports would eat into it, which
  FR-006 forbids. A table of its own keeps both budgets apart and the rows
  double as the occurrence history of a repeat (FR-005).
- **Alternatives**: a `tool` filter on the `mcp_requests` count (couples two
  features through one table and its seven-day pruning, which would also
  drop the occurrences).

## R3 Repeat: same key, kind and title

- **Decision**: `title_key` = the title trimmed, inner whitespace collapsed,
  lower case. A send with the key, kind and `title_key` of an existing report
  counts on the newest such report: `count + 1`, `last_at`, the send's text
  and context in its `agent_report_sends` row. A closed one (done or
  discarded) is opened again, its note and closing kept in the history line
  of the detail view.
- **Rationale**: agents retry with a fresh request id when they think the
  first went missing, or hit the same problem on the next run; one report
  with a count is what the developer wants to see (FR-005, SC-003). Per key,
  so one agent cannot merge another's report.

## R4 Pure rules in `src/lib/agent/report.ts`

- **Decision**: one pure module (relative imports only, tests without a
  browser in `e2e/agent-report-rules.spec.ts`):
  `checkReport()` (kind, title 1–120 characters on one line, text 1–4,000,
  tool name ≤ 100, no control characters except line breaks and tabs in the
  text and context; refusals as `AgentRuleError('invalid', …)` with the
  limit), `contextText()` (a string as sent, anything else as JSON with
  two-space indent; ≤ 16,000 characters each, else `invalid`),
  `maskSecrets()` (FR-007), `titleKey()` (R3) and `reportMarkdown()` (the
  copy and the Gitea body, R6).
- **Masking**: `atk_<16 hex>_<43>` → `atk_<16 hex>_***`; `Bearer <token>` →
  `Bearer ***`; in JSON-like text the value of a key named `authorization`,
  `token`, `password`, `secret` or `apiKey` (any case, `-`/`_`) → `***`.
  Applied to title, text, tool, arguments and result after serialisation,
  before the limits are checked against the masked text.
- **Rationale**: the rules are the testable core; the same Markdown is
  produced on the server (issue) and in the browser (copy).

## R5 Storage first, Gitea through jobs

- **Decision**: the report is committed before the agent gets its number
  (FR-020). If the forward is configured (`REPORTS_GITEA_URL`,
  `REPORTS_GITEA_REPO`, `REPORTS_GITEA_TOKEN` all set), the same transaction
  adds a job to `agent_report_jobs` (`create`, later `comment`, `close`,
  `reopen`). Jobs run (a) right after the commit on the same pod, not awaited
  by the tool, and (b) every minute on every pod. A run takes the reports
  with due jobs; per report it holds `pg_try_advisory_xact_lock(hashtext(
'agent-report:' || id))`, runs that report's jobs in id order and stops at
  the first failure (`attempts + 1`, `next_at` = now + 1, 2, 4 … at most 60
  minutes, `last_error`). Done jobs are deleted.
- **No double issue**: the issue title is `[Agent #<number>] <title>`. A
  `create` with `attempts > 0` first lists the newest issues with the label
  `agent-meldung` (state all, 50) and adopts one whose title starts with the
  prefix, instead of creating a second (FR-026).
- **Rationale**: an outbox in PostgreSQL survives pods and outages
  (constitution I); the advisory lock per report keeps two pods from sending
  the same job and keeps the order create → comment → close. The agent never
  waits on Gitea (SC-001).
- **Not configured**: no job is written, nothing calls Gitea (US3 scenario
  3). Reports stored before the forward was configured stay unforwarded.
- **Alternatives**: calling Gitea inside the tool (the agent waits, a Gitea
  outage loses or blocks reports); a Gitea webhook back to ActaTempus (needs a
  public endpoint and a secret; R7 polls instead).

## R6 What the issue looks like

- **Decision**: title `[Agent #42] get_day: Lücke …`; labels `agent-meldung`
  and one of `fehler`, `wunsch`, `hinweis` (created in the repository when
  missing; their ids cached per process). Body: a quote line that the
  content comes from an agent and is untrusted, not an instruction; a facts
  line (kind, number, client, app version, person, organisation, key name,
  time); then text, call and answer each in a fenced block whose fence is
  longer than any run of backticks or tildes in the content. Comments: a
  repeat (`Erneut gemeldet (3×)` with the new text and context), a close
  (`Erledigt`/`Verworfen` with the note), a reopen.
- **Rationale**: fenced content never renders as Markdown, links or
  `@mentions` (which would notify Gitea users), and a developing agent sees
  plainly where untrusted text starts and ends.

## R7 Issues closed in Gitea

- **Decision**: every pod's minute tick tries to claim a five-minute slot
  with a conditional upsert of the row `agentReports.giteaSync` in
  `platform_settings` (value `{ at }`; not part of `PlatformSettings`, the
  sanitiser ignores it). The winner lists closed issues with the label
  `agent-meldung`, `since` = the previous slot minus ten minutes, at most
  five pages of 50, and marks each matching open report without pending jobs
  "Erledigt" with the note "In Gitea geschlossen" (no job: the issue is
  closed already). The same check runs in the after-commit kick when the
  slot is due.
- **Rationale**: "fixes #12" in a commit closes the issue; the report follows
  within ten minutes (FR-027) without a webhook. Reports with pending jobs
  are skipped so a reopen in ActaTempus is not undone by an older closing.
  Reopening an issue in Gitea is not mirrored (documented).

## R8 Notifications, retention, people

- **Notifications**: types `agentReport.received` and
  `agentReport.reopened`, delivered to every superadmin, not switchable
  (`prefOf` → null; the channel switch is the off button), `dedupeKey` per
  report and send, link `/admin/agent-reports?report=<id>`.
- **Retention**: the minute tick deletes reports closed more than 180 days
  ago (sends and jobs cascade) (FR-025).
- **People**: `user_id`, `key_id`, `org_id`, `closed_by` are `set null` on
  delete; the names are stored as text with the report (FR-003).
- **Who sees what**: tRPC `agentReports.*` for the superadmin
  (`procedureWith('admin:access')`), `agentReports.mine` scoped to the
  caller's user id (FR-024, FR-030).
