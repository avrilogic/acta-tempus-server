# Feature Specification: Reports go to postgate instead of Gitea

**Feature Branch**: `016-postgate-reports` (work happens on a worktree branch; the name labels the folder)

**Created**: 2026-12-11

**Status**: Built 2026-12-11, not committed

**Input**: The session that built postgate, 2026-12-11 (German, abridged):
"Switch the reports of ActaTempus (bugs, ideas, notes from agents and
people) from Gitea to postgate: exactly the section 'ActaTempus' of
`postgate/docu/integration.md`. Settings `postgate_url` and `postgate_key`
instead of the Gitea settings; without them reports stay local as today.
`SubmitReport` replaces the Gitea job `create`, `AppendToReport` the repeat
comments. A feed consumer maps REPLY, STATUS, FORWARDED and DELETED onto
`agent_reports`. The Gitea client and `syncClosedIfDue` go. No data
migration. Behaviour change to name in docs and release notes: agent reports
no longer reach Gitea automatically; a person checks them in postgate for
personal data and forwards them."

## Context

Since specs/014 agents report over MCP (`report_issue`) and people from the
user menu ("Fehler melden"). Every report is stored in `agent_reports`
first; with `REPORTS_GITEA_*` set, an outbox (`agent_report_jobs`) turns it
into a Gitea issue, comments repeats, closes and reopens the issue with the
superadmin's status, and a five-minute sync closes reports whose issue was
closed in Gitea.

postgate is a central inbox for
reports from several tools. A tool submits with an API key; the report
stays in postgate's inbox until a person has checked it for personal data
(edits the text, blacks out the screenshot) and forwarded it to Gitea by
hand. Replies, status changes, the forward and a deletion come back to the
tool through a feed. The contract is `postgate/proto/postgate/v1/report.proto`
(Connect RPC, `Authorization: Bearer pgk_…`).

ActaTempus stops talking to Gitea and talks to postgate only.

## User Scenarios & Testing _(mandatory)_

### User Story 1 - A report reaches postgate (Priority: P1)

An agent sends `report_issue`, or a person sends "Fehler melden" with a
screenshot. As before the report is stored in ActaTempus and the sender gets
its number at once. With postgate configured, ActaTempus submits it to
postgate in the background, with the screenshot and the agent's call as
context; postgate's ticket id and number are stored with the report.

**Why this priority**: It is the switch itself.

**Independent Test**: With `POSTGATE_URL` and `POSTGATE_KEY` pointing at a
fake of the contract, send a report over MCP and one from the user menu with
a screenshot; each arrives once as `SubmitReport` with the fields of
FR-003, and the report shows postgate's number.

**Acceptance Scenarios**:

1. **Given** postgate configured, **When** an agent sends a new report,
   **Then** postgate receives one `SubmitReport` with `request_id` and
   `external_id` = the report's id, kind, source "agent", title, text,
   reporter (user id and name), client, app version and the context `tool`,
   `arguments`, `result` (already masked), plus organisation, key and the
   ActaTempus number; ActaTempus stores the answered ticket id and number.
2. **Given** a person's report with a screenshot, **When** it is submitted,
   **Then** the screenshot travels in the same call, with page and browser.
3. **Given** postgate is down or answers `unavailable`, **When** the report
   is sent, **Then** the sender still gets the number at once; the
   submission waits with back-off (1, 2, 4 … minutes, at most 60) and the
   superadmin sees the error.
4. **Given** the answer of a submission got lost, **When** it is retried,
   **Then** postgate gets the same `request_id` and content, and exactly one
   ticket exists.
5. **Given** postgate is not configured, **When** a report is sent, **Then**
   it stays in ActaTempus as today and no job is queued.

---

### User Story 2 - A repeat is appended (Priority: P1)

An agent sends the same kind and title again. ActaTempus counts the repeat
on its report as today and appends the new text and call to the postgate
ticket with `repeat = true`; postgate reopens a done or declined ticket.

**Independent Test**: Send a report and then the same kind and title again;
postgate receives one `AppendToReport` addressed by the report's id with
`repeat = true` and the new text.

**Acceptance Scenarios**:

1. **Given** a report with a postgate ticket, **When** the agent repeats
   it, **Then** postgate receives `AppendToReport` with `external_id` = the
   report's id, `repeat = true` and the repeat's text and call as plain
   text.
2. **Given** a report whose submission is still waiting, **When** it is
   repeated, **Then** the append waits behind the submission and runs after
   it.
3. **Given** a report from before the switch (forwarded to Gitea, no
   ticket), **When** it is repeated, **Then** it is submitted to postgate
   first, then the repeat is appended.
4. **Given** a report deleted in postgate, **When** the agent repeats it,
   **Then** it counts as a new report with a new number and a new ticket.

---

### User Story 3 - Answers and status come back (Priority: P1)

A member in postgate replies to a report, sets it to done or declined, or
forwards it to Gitea. ActaTempus reads postgate's feed for its tool and
keeps the report in step; the person who reported (or whose key reported)
gets a notification and sees the reply under "Deine Meldungen" in the
profile.

**Independent Test**: Let the fake publish a reply, a status DONE, a status
DECLINED, a forward and a deletion for submitted reports; each report
follows within seconds, the reporter gets one notification per reply and
per status change, the cursor survives a restart.

**Acceptance Scenarios**:

1. **Given** a reply in postgate, **When** the feed delivers it, **Then**
   the reporter gets a notification with the text, and the reply appears
   with author and time under the report in "Deine Meldungen" and in the
   superadmin's detail.
2. **Given** a status change, **When** the feed delivers it, **Then** the
   report's status follows (DONE → done, DECLINED → discarded, NEW/OPEN →
   open), closed by postgate, and the reporter is notified with an optional
   message. A status update that changes nothing locally and has no message
   notifies nobody.
3. **Given** a forward, **When** the feed delivers it, **Then** the issue
   link is stored and shown to the superadmin.
4. **Given** a deletion in postgate, **When** the feed delivers it, **Then**
   the report is discarded and marked "von den Entwicklern entfernt".
5. **Given** several ActaTempus replicas, **When** they run, **Then** one
   of them reads the feed; an update is applied once, also if two read it.
6. **Given** the stream fails (postgate restarts, a proxy cuts it), **When**
   the next minute comes, **Then** ActaTempus pulls what it missed with
   `PullUpdates` from the stored cursor and opens the stream again.

---

### Edge Cases

- An update for a report ActaTempus does not know (deleted locally, other
  installation on the same tool): the cursor moves on, nothing else happens.
- `AppendToReport` answers `not_found` (ticket deleted, the deletion not
  read yet): the repeat stays in ActaTempus, the job is dropped.
- `invalid_argument` or `already_exists` cannot be fixed by retrying soon:
  the job waits a day and shows the error.
- Jobs left from the Gitea forward (`attach`, `comment`, `close`, `reopen`)
  are dropped without a call; a waiting `create` goes to postgate.
- The superadmin's status buttons in ActaTempus stay, but act only in
  ActaTempus: postgate has no call for them; a later status from postgate
  wins.

## Requirements _(mandatory)_

### Functional Requirements

- **FR-001**: Settings `POSTGATE_URL` (http or https, no trailing slash) and
  `POSTGATE_KEY` (secret) replace `REPORTS_GITEA_URL`, `REPORTS_GITEA_REPO`
  and `REPORTS_GITEA_TOKEN`. The forward is on only with both set.
- **FR-002**: Every call goes from the server with `Authorization: Bearer
<key>`; the key never reaches a browser, a log line or an error shown to
  people.
- **FR-003**: A new report queues one job `create`, which calls
  `SubmitReport` with the fields of US1 scenario 1 and 2 and stores
  `ticket_id` and `number`. A `duplicate` answer is taken as the ticket.
- **FR-004**: A repeat queues one job `append`, which calls
  `AppendToReport` (`external_id` = report id, `request_id` = report id and
  job id, `repeat = true`) with the repeat as plain text of at most 20,000
  characters. Jobs of a report run in order; an `append` creates the ticket
  first when there is none.
- **FR-005**: Retries keep the request id and the content. `unavailable`,
  network errors, `unauthenticated`, `resource_exhausted` and other
  server-side errors wait 1, 2, 4 … 60 minutes; `invalid_argument` and
  `already_exists` wait a day; `not_found` on an append drops the job.
- **FR-006**: One feed consumer per installation, chosen by a PostgreSQL
  advisory lock held on its own connection; `WatchUpdates` from the stored
  cursor, reconnecting when no message (heartbeat included) came for
  60 seconds; each minute without a stream, `PullUpdates` from the cursor
  and a new stream.
- **FR-007**: Each update is applied in one transaction that moves the
  cursor only forward; an update whose cursor step fails was applied
  already and is skipped.
- **FR-008**: The mapping of FR-007: REPLY → stored, reporter notified;
  STATUS → status (DONE → done, DECLINED → discarded, NEW/OPEN → open),
  `closed_by` null, stored and notified when the status changed or a
  message came; FORWARDED → issue link stored; DELETED → discarded, marked
  deleted, stored. The report is found by `external_id`, else by ticket id.
- **FR-009**: The reporter sees the stored replies, status messages,
  forward and deletion of their reports in "Deine Meldungen"; the
  superadmin sees them in the report's detail with postgate's number and
  the issue link. Text from postgate is plain text, never markup.
- **FR-010**: The Gitea client, its labels, the issue sync
  (`syncClosedIfDue`) and the Gitea settings are removed. Existing reports
  and their Gitea issues stay as they are; no data migration.
- **FR-011**: Docs and both release notes name the behaviour change: agent
  reports no longer reach Gitea automatically; a person checks them in
  postgate for personal data and forwards them.

### Key Entities

- **Report** (`agent_reports`): gains postgate's ticket id and number and
  the time of a deletion in postgate.
- **Report update** (`agent_report_updates`, new): what postgate said about
  a report: kind, status after it, text, author, issue link, time, feed seq.
- **Feed cursor**: the last applied `seq`, in `platform_settings`.

## Success Criteria _(mandatory)_

- **SC-001**: Every report and repeat sent while postgate is reachable is in
  postgate within a minute, exactly once.
- **SC-002**: A reply or status change in postgate reaches the report and
  the reporter's notifications within seconds while the stream is open, and
  within two minutes after a stream failure.
- **SC-003**: No code path calls Gitea for reports any more.

## Assumptions

- `POSTGATE_URL` is reachable from the container, for example
  `http://postgate:8790` in the same Docker network. With https and a CA of its
  own, the container has to trust that CA.
- The operator creates the key in postgate (Tools → ActaTempus → Create key) and
  sets it as `POSTGATE_KEY`.
- One ActaTempus installation per postgate tool. A second installation on
  the same tool would share the feed (updates for unknown reports are
  skipped).
