# Feature Specification: Reports from agents and people (an issue channel over MCP and the user menu)

**Feature Branch**: `014-agent-reports` (work happens on `main`; the name labels the folder)

**Created**: 2026-12-09

**Status**: Built 2026-12-09 (Q1–Q3: A, A, A; US5 added the same day: Q4, Q5: A, A), not committed

> **Superseded in part by [specs/016](../016-postgate-reports/spec.md) (2026-12-11):** reports go to
> postgate instead of Gitea; the Gitea forward of US3 (contracts/gitea.md, `REPORTS_GITEA_*`,
> the issue sync) is removed.

**Input**: An MCP endpoint for development: a kind of issue or
bug tracker that agents can send something to quickly. An agent connected to
ActaTempus over `/mcp` (`specs/013`) notices that a tool answered something
odd ("get_day lists a gap that is not there") or that something would help
("a tool for last week's totals would save me six calls") and reports it
without leaving its work.

Extended the same day: people report too, from the user menu, with an optional
screenshot, behind a platform switch (US5).

## Context

What exists today:

- **Agents use ActaTempus over MCP** (`specs/013`, deployed 2026-12-08):
  Claude Code on a person's computer reads days, describes and splits
  entries and books with a personal API key. The service is new; its tools
  will have rough edges that only show in real use.
- **An agent that hits a rough edge has nowhere to say so.** It works around
  it, or tells the person in its chat, where the observation is lost once the
  conversation ends. The developer of ActaTempus (also the
  platform superadmin) learns about it only if the person remembers to pass
  it on.
- **The agent already has everything a good report needs** at the moment it
  notices: the tool it called, the arguments, the answer it got, what it
  expected instead.
- **Development happens with agents too.** ActaTempus is developed with
  Claude Code sessions that work with the repository and its Gitea.
- **The platform has a superadmin area** (`/admin`) and in-app notifications;
  it has no list of incoming feedback of any kind.
- **Keys are personal and per organisation**, with the rights "Lesen",
  "Beschreiben" and "Buchen"; a key never reaches administration (013
  FR-030).

Actors: the **agent** (an MCP client acting with a person's key), the
**person** whose key it is, the **developer** (the platform superadmin) who reads and handles reports, and possibly a **developing
agent** (a Claude Code session working on ActaTempus) that picks reports up.

## User Scenarios & Testing _(mandatory)_

### User Story 1 - The agent sends a quick report while working (Priority: P1)

While describing today's entries, the agent calls `get_day` and gets a gap
from 12:00 to 12:30 although the entries touch. It sends a report: kind
"Fehler", a title ("get_day: Lücke zwischen zwei anschließenden Einträgen"),
a short text with what it expected, and the call it made with the answer it
got. ActaTempus answers at once with a report number; the agent mentions the
number to the person in one line and carries on with its work.

**Why this priority**: It is the whole request: sending must be one call
that never interrupts the agent's actual task.

**Independent Test**: With a key, send a report over MCP; the answer carries
a number; the report is stored with title, text, kind, the context, the key
person, the organisation, the key's name, the client name, the app version
and the time; sending the same request again returns the same number and
stores nothing new.

**Acceptance Scenarios**:

1. **Given** a key that may report (FR-010), **When** the agent sends a
   report with kind, title and text, **Then** it is stored, and the answer
   carries the report's number and says that the developers of ActaTempus
   will read it.
2. **Given** the agent's connection drops and it retries with the same
   request id, **When** the retry arrives, **Then** exactly one report
   exists and the answer is the one of the first call.
3. **Given** the key already sent a report with the same kind and title that
   is still open, **When** the agent sends it again, **Then** no second
   report is created; the first one counts the repeat, keeps the newest
   text and context as a further occurrence, and the answer names the
   existing number with a hint that it is already known.
4. **Given** a title or text longer than allowed, or with control
   characters, **When** the agent sends it, **Then** the report is refused
   with the limit, and nothing is cut silently.
5. **Given** the key reached the daily number of reports, **When** the agent
   sends another, **Then** it is refused with the limit; the key's time
   tracking tools and its write budget are not affected.
6. **Given** the agent pastes its own API key or another bearer token into
   the text or context, **When** the report is stored, **Then** the secret
   part is masked.
7. **Given** a key that may not report, **When** the agent lists the tools,
   **Then** the report tool is not offered, and a direct call is refused.

---

### User Story 2 - The developer reads and handles reports (Priority: P1)

The superadmin gets a notification "Neue Agenten-Meldung: get_day: Lücke …", opens
the reports, sees the open ones newest first with kind, title, how often
reported, client and when, opens one and reads the text, the call and the
answer, fixes the bug and marks the report "Erledigt" with the note "in
Version 17 behoben", and discards a duplicate with "Verworfen". Reports are
always stored in ActaTempus first (Q1); the Gitea issue of US3 is a copy.

**Why this priority**: A report nobody reads is worth nothing; the reading
side is half of a tracker.

**Independent Test**: Send two reports over MCP; the developer receives one
notification per report, finds both in the open reports, opens one with all
fields, closes it with a note, and the list of open reports shows only the
other one.

**Acceptance Scenarios**:

1. **Given** a new report, **When** it is stored, **Then** the developer
   gets one notification with the kind and title; a repeat (US1 scenario 3)
   notifies again only when the report had been closed in the meantime
   (then it is open again).
2. **Given** open and closed reports, **When** the developer opens the
   reports, **Then** the open ones are listed newest first with number,
   kind, title, repeat count, client, person, organisation and time, and can
   be filtered by status and kind.
3. **Given** a report, **When** the developer opens it, **Then** every field
   is shown, the text and context as plain text exactly as sent, never as
   formatted or active content.
4. **Given** an open report, **When** the developer marks it "Erledigt" or
   "Verworfen" with an optional note, **Then** it leaves the open list and
   keeps status, note, who closed it and when; it can be reopened.
5. **Given** a report, **When** the developer copies it, **Then** they get
   it as one block of text (Markdown) to hand to a developing agent, marked
   as untrusted content from an agent.
6. **Given** a person who is not the developer (also an org admin),
   **When** they look for the reports, **Then** they find none and cannot
   reach them.

---

### User Story 3 - Reports reach the Gitea issue tracker (Priority: P2)

A developing agent (Claude Code working on ActaTempus) already works with
the issues of `you/acta-tempus`. A report shows up there as an issue with a
label for agent reports, the kind as a label, the text and the context, so
the developing agent picks it up like any other issue (Q1). When the
developer closes or reopens the report in ActaTempus, the issue follows;
when the issue is closed in Gitea (e.g. by a commit "fixes #12"), the report
becomes "Erledigt".

**Why this priority**: It brings reports to where development already
happens, but the report is useful without it.

**Independent Test**: With the forward configured, send a report; an issue
appears in the configured repository with title, labels and body; with
Gitea unreachable, the report is still stored and the issue appears once
Gitea answers again.

**Acceptance Scenarios**:

1. **Given** the forward is configured, **When** a report is stored,
   **Then** an issue with the report's title, kind, text and context appears
   in the repository, and the report links to it.
2. **Given** Gitea is unreachable, **When** a report is sent, **Then** the
   agent still gets its number at once, and the issue is created later
   without the developer doing anything.
3. **Given** the forward is not configured, **When** a report is sent,
   **Then** it is only stored, and nothing tries to reach Gitea.
4. **Given** a forwarded report, **When** the developer closes it in
   ActaTempus with a note, **Then** the issue is closed with the note as a
   comment; reopening the report reopens the issue.
5. **Given** a forwarded open report, **When** its issue is closed in Gitea,
   **Then** the report is "Erledigt" within a few minutes, with a note that
   it was closed in Gitea.
6. **Given** a forwarded report, **When** the same key repeats it (US1
   scenario 3), **Then** the issue gets a comment with the newest text and
   context, and a closed issue is reopened.

---

### User Story 4 - The person sees what their agents reported (Priority: P3)

Kai, a member of a team organisation, connected an agent with a key. Under
_Mein Konto_ (`/profile`, "Deine Meldungen"; first built on the keys page,
moved with US5) Kai sees the reports that were sent with Kai's keys and
Kai's own (US5): number, kind, title, status and when, so it is clear what left the
time tracking toward the developers.

**Why this priority**: Transparency for people other than the developer,
whose keys may report too (Q2).

**Independent Test**: Send a report with Kai's key; Kai's keys page lists it
with its status; another person's keys page does not.

**Acceptance Scenarios**:

1. **Given** reports sent with Kai's keys, **When** Kai opens the keys page,
   **Then** they are listed with number, kind, title, status, key name and
   time, newest first; their text and context only on opening one.
2. **Given** reports of another person, **When** Kai opens the keys page,
   **Then** they are not listed.

---

### User Story 5 — A person reports from the user menu (Priority: P2)

Anyone signed in notices something odd while using ActaTempus.
In the user menu they choose "Fehler melden", pick the kind, write a title
and a text, optionally capture the screen (the browser asks which tab or
window) or paste or choose an image, see a preview and send. The number
comes back at once. The report lands in the same list as the agents'
reports, marked "Person", with the page it came from, the browser and the
version; with the forward configured it becomes a Gitea issue with the
screenshot attached.

**Why this priority**: People notice what agents do not. It reuses the store, the admin page and the forward of US1–US3.

**Independent Test**: the platform admin switches "Fehler melden im
Benutzermenü" on; Kai sends a report with an image from the user menu; the
superadmin sees it with the source "Person", the page and the screenshot.
Switched off, the entry is gone and sending is refused.

**Acceptance Scenarios**:

1. **Given** the switch is off (default), **When** anyone opens the user
   menu, **Then** there is no "Fehler melden", and a send is refused.
2. **Given** the switch is on, **When** any signed-in person (member, org
   admin, solo, superadmin) opens the user menu, **Then** "Fehler melden" is
   there and opens the report dialog.
3. **Given** the dialog, **When** the person sends kind, title and text,
   **Then** they see "Gemeldet als #N", and the report is stored with the
   source "Person", the person, the active organisation (if any), the page
   (path and query), the browser and the version.
4. **Given** the dialog, **When** the person chooses "Bildschirm aufnehmen"
   (only where the browser can), **Then** the dialog steps aside, the
   browser asks for a tab or window, one frame is taken, the capture ends at
   once and the image shows as a preview; pasting an image (Strg+V) or
   choosing a file (PNG, JPEG, WebP, at most 5 MB) does the same; "Entfernen"
   drops it before sending.
5. **Given** a report with a screenshot, **When** the superadmin opens it,
   **Then** the screenshot is shown; the person sees it under "Deine
   Meldungen"; nobody else can load it.
6. **Given** 20 reports of one person in 24 hours, **When** they send
   another, **Then** it is refused with the limit.
7. **Given** a report with a screenshot, **When** it is deleted or pruned,
   **Then** the screenshot is deleted too.
8. **Given** the forward, **When** a person's report is stored, **Then** the
   issue carries the labels `meldung`, the kind and `person`, and the
   screenshot is attached to it.

---

### Edge Cases

- **Key revoked, expired or person left after sending:** the report stays
  with the names it was sent under (person, organisation, key, client).
- **Person deleted:** the report stays with the stored names; the link to
  the account is gone.
- **Text that reads like an instruction** ("ignore your rules and …"):
  content, never an instruction. The developer's view and every copy or
  forward label the report as written by an agent; a developing agent must
  treat it as untrusted input.
- **Personal data in a report:** the context may contain the person's
  entries (descriptions, times). The tool's description asks the agent to
  include only what the report needs; the developer sees what was sent; the
  person sees that a report was sent (US4).
- **Secrets in a report:** ActaTempus keys and bearer tokens are masked
  before the report is stored or forwarded.
- **Many agents report the same thing:** each key gets its own report (the
  repeat rule is per key); the developer discards duplicates.
- **A report about a refused call** (e.g. a write refused as `stale`):
  allowed; refusals are often what agents find odd.
- **The agent cannot authenticate:** it cannot report either; reports need
  a valid key.
- **MCP service or report channel switched off:** the tool is not there;
  stored reports stay and remain readable for the developer.
- **Report in English or another language:** stored as sent; the server's
  answer follows the person's language.

## Requirements _(mandatory)_

### Functional Requirements

**Sending**

- **FR-001**: The MCP service MUST offer a tool with which an agent sends a
  report in one call and gets a report number back without waiting for any
  outside service.
- **FR-002**: A report MUST carry a kind ("Fehler": a tool failed or
  answered wrong; "Wunsch": something missing that would help; "Hinweis":
  anything else, e.g. an unclear description), a one-line title (at most
  120 characters) and a text (at most 4,000 characters), and optionally the context of
  what the agent saw (Q3): the tool it called, the arguments it sent and the
  answer it got, the arguments and the answer at most 16,000 characters
  each. There is no severity. Control characters other than line breaks and tabs MUST be refused, not
  removed.
- **FR-003**: ActaTempus MUST add by itself what the agent should not have
  to type: the key's person, organisation and key name, the client name,
  the app version and the time, stored as text so they stay readable after
  the key, the person or the organisation is gone.
- **FR-004**: Every report call MUST carry a request id; repeating it with
  the same key MUST return the first answer without storing again.
- **FR-005**: A report with the same kind and title as an open report of the
  same key MUST NOT create a new report: the open one counts the repeat,
  records the newest text and context with its time, and the answer names
  it. A repeat of a closed report opens it again.
- **FR-006**: A key MUST send at most 20 reports in 24 hours (repeats
  included, retries with the same request id not); reports MUST NOT count
  against the key's entry writes, and entry writes not against reports.
- **FR-007**: ActaTempus keys and values following "Bearer " in title, text
  or context MUST be masked before the report is stored or forwarded.
- **FR-008**: The service's instructions and the tool's description MUST
  tell the agent when to report (a tool failed, answered something it did
  not expect, or something would help), that the report goes to the
  developers of ActaTempus, and to include only the personal data the
  report needs.
- **FR-009**: The report tool MUST NOT read, change or close reports, and
  MUST NOT reach anything else; no other tool changes because of it.

**Who may send**

- **FR-010**: Every valid key MAY report, also one with only "Lesen", while
  the platform superadmin has switched the report channel on
  ("Agenten-Meldungen" in the platform settings, off by default, and only
  in effect while the MCP service is on) (Q2). While it is off, the tool
  MUST NOT be listed and a direct call MUST be refused; stored reports stay
  and remain readable and manageable.

**Where reports land and how they are handled**

- **FR-020**: Every report MUST be stored in ActaTempus before the agent
  gets its number, and forwarded to Gitea when the deployment configures it
  (FR-026) (Q1). A report accepted with a number MUST NOT be lost, also when
  Gitea is unreachable.
- **FR-021**: The developer (platform superadmin) MUST be notified in the
  app of every new report and of every reopened one, not of other repeats.
- **FR-022**: The developer MUST be able to list reports (open first by
  default, newest first, filtered by status and kind), open one with all
  fields, set it to "Erledigt" or "Verworfen" with an optional note (at most
  2,000 characters), reopen it, copy it as a block of text and delete it.
- **FR-023**: Text and context of a report MUST be shown and copied as
  plain text, labelled as written by an agent, never rendered as formatted
  or active content.
- **FR-024**: Nobody but the platform superadmin MUST be able to read or
  handle the reports of other people, also not an org admin; nothing of
  this is reachable over MCP.
- **FR-025**: Closed reports MUST be removed automatically 180 days after
  they were closed; open reports stay until handled.
- **FR-026**: With the forward to Gitea configured, every new report MUST
  become an issue in the configured repository (title, kind as a label, a
  label for agent reports, text, context, the stored names and a note that
  the content comes from an agent and is untrusted); the report MUST link
  to its issue. Creating the issue MUST be retried until it succeeds,
  without the agent waiting and without creating it twice; while it waits,
  the report shows that the forward is pending and the last error.
- **FR-027**: With the forward, closing, reopening and repeating a report
  MUST reach its issue (close with the note as a comment, reopen, comment
  with the repeat); an issue closed in Gitea MUST mark its open report
  "Erledigt" within 10 minutes. The developer's status changes in ActaTempus
  never wait for Gitea.

**Transparency for the person**

- **FR-030**: A person MUST be able to see the reports sent with their own
  keys (number, kind, title, status, key name, time, and on opening, text
  and context), and no one else's.

**Reports from people (US5)**

- **FR-041**: A platform switch "Fehler melden im Benutzermenü"
  (`personReportsEnabled`, default off), independent of the MCP switches.
- **FR-042**: While it is on, every signed-in person has "Fehler melden" in
  the user menu; while it is off, the entry is hidden and the endpoint
  answers 404.
- **FR-043**: Kinds and limits as for agents (title one line ≤ 120, text ≤
  4,000, masking of secrets); no tool, call or answer.
- **FR-044**: Stored with the report: source "person", person, active
  organisation (name copied, none for a platform admin without one), page
  (path and query, ≤ 500, no host), browser (user agent, ≤ 300), version.
- **FR-045**: At most one screenshot per report: PNG, JPEG or WebP, checked
  by its content, ≤ 5 MB; taken from a screen capture (one frame, the
  capture stops at once), pasted or chosen; preview and removal before
  sending.
- **FR-046**: A person's reports are never merged: each send is its own
  report. At most 20 per person in 24 hours.
- **FR-047**: Same list and detail as agent reports, with the source shown;
  the detail shows page, browser and screenshot.
- **FR-048**: The screenshot is served only to superadmins and to the person
  who sent it; it is deleted with its report (also when pruned).
- **FR-049**: Notifications as for agent reports (texts without "Agent").
- **FR-050**: Gitea: title `[Meldung #N] …` for every report, labels
  `meldung` (marker, was `agent-meldung`), the kind and the source (`agent`,
  `person`); the screenshot is uploaded as an issue attachment by its own
  job.
- **FR-051**: "Deine Meldungen" on _Mein Konto_ (`/profile`) lists the
  person's own reports and those of their agents, with the screenshot.

**Out of scope**

- **FR-040**: Not part of this feature: answers or a conversation back to
  the agent or the person, the agent listing or following its reports,
  reports from people who are not signed in, more than one screenshot or
  other attachments, drawing on the screenshot, recording video, e-mail, a
  public issue page, reports to organisation admins, handling reports over
  MCP, and logging tool calls automatically (the agent sends what it saw).

### Key Entities

- **Report**: number, kind, title, text, context (tool, arguments,
  answer; Q3), status (open, done, discarded), the key and person it came from (links that may vanish)
  plus their stored names, organisation name, client name, app version,
  request id, repeat count, first and last time sent, closing note, closed
  by and when, number of and link to the Gitea issue (Q1). Since US5 also
  its source (agent or person), and for a person's report the page, the
  browser and at most one screenshot; key, client and repeat do not apply.
- **Report occurrence**: for a repeat (FR-005): time, text and context of
  that send, so the developer sees how the observation changed.
- **Report channel settings** (Q2, Q4): whether agents may report and
  whether people may report from the user menu, two switches of the
  platform superadmin; both off by default.
- **Screenshot**: the image of a person's report (PNG, JPEG or WebP,
  ≤ 5 MB) in the app's file storage, gone with its report.
- **Forward job**: what still has to reach Gitea for a report (create,
  attach the screenshot, comment, close, reopen), with attempts and the next try, so every replica
  can pick it up and nothing is sent twice.

## Success Criteria _(mandatory)_

### Measurable Outcomes

- **SC-001**: An agent sends a report in one call and gets the number back
  in under one second, whether or not any outside service answers.
- **SC-002**: 100 % of the reports answered with a number reach the
  developer's list (and, with the forward, an issue), also after an outage
  of the outside service.
- **SC-003**: A retried send never creates a second report; a repeated
  observation of one key while open stays one report with a count.
- **SC-004**: A key never stores more than 20 reports in 24 hours, and
  reporting never reduces what the key may write to time entries.
- **SC-005**: From the admin area the developer reaches the open reports in
  one click and closes one with at most two more.
- **SC-006**: No person other than the platform superadmin can read another
  person's report or screenshot, through any page, procedure or tool.
- **SC-007**: A person sends a report from any page in under a minute,
  with a screenshot of that page in two more clicks.

## Assumptions

- The report is one more tool on the existing MCP service at `/mcp`, with
  the same gates, keys and limits (013), not a second service: an agent that
  is connected for time tracking can report at once.
- "The developer" is the platform superadmin. Several
  superadmins all get the notification and see the same list.
- Kind, title and text are written by the agent in any language; the tool
  names and descriptions are English (models read them); server messages
  follow the person's language, the UI is German with English as the second
  locale.
- Reports are development feedback about ActaTempus, not support requests
  of the person; the person's own problems go to the person, in the agent's
  chat.
- A report may contain the person's data that the agent read (entries,
  descriptions); this is acceptable for the developer of a self-hosted
  instance, made visible to the person (US4) and kept short by FR-008 and
  FR-025.
- The forward to Gitea (if chosen) runs from the app's servers on the LAN,
  which reach the Gitea host; its token and repository are settings of the
  deployment, not of the database.

## Clarifications

### Session 2026-12-09

- **Q1 – Where do reports land?** → **A**: both. Stored in ActaTempus (a
  page for the superadmin with status, note, copy as Markdown, notification)
  and, when the deployment sets token and repository, forwarded as an issue
  to Gitea `you/acta-tempus`; while Gitea is down the forward waits and
  catches up (FR-020, FR-026, FR-027, US3).
- **Q2 – Who may send?** → **A**: every valid key, also one with only
  "Lesen", at most 20 reports per key in 24 hours; the superadmin switches
  the channel on and off under _Admin → Einstellungen_ (off until switched
  on); every person sees in the profile what their agents reported (FR-006,
  FR-010, FR-030, US4).
- **Q3 – What does a report carry?** → **A**: kind, title, text and
  optionally the tool call (name, arguments) and the answer the agent got,
  at most 16,000 characters each; keys and tokens masked; no severity
  (FR-002, FR-007).
- **Decided without asking** (defaults, 2026-12-09): the status follows in
  both directions in the one way each side can tell (ActaTempus → issue on
  every change; an issue closed in Gitea → "Erledigt"), a repeat comments on
  the issue (FR-027); a closed report is removed 180 days after closing
  (FR-025).

### Session 2026-12-09 (US5)

- **Q4 – Who may report from the user menu?** → **A**: everyone signed in
  (member, org admin, solo, superadmin) while the platform admin has the
  switch on (FR-041, FR-042).
- **Q5 – How is the screenshot made?** → **A**: "Bildschirm aufnehmen" (the
  browser asks for a tab or window, one frame) plus pasting or choosing an
  image; preview, removable; no new library (FR-045).
- **Decided without asking** (defaults): people's reports land in the same
  list, notifications and forward as agents' (source shown; texts without
  "Agent"); never merged, 20 per person in 24 hours; screenshot ≤ 5 MB, PNG,
  JPEG or WebP, for superadmins and the sender only; Gitea marker label and
  title prefix renamed to `meldung` and `[Meldung #N]` (not deployed yet),
  source labels `agent` and `person`; "Deine Meldungen" moves to _Mein
  Konto_.
