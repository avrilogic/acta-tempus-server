# Feature Specification: ActaTempus as a bridge for agents

**Feature Branch**: `013-agent-bridge` (work happens on `main`; the name labels the folder)

**Created**: 2026-12-08

**Status**: Built 2026-12-08 (Q1–Q3: A, A, A) ([plan.md](plan.md), [tasks.md](tasks.md))

**Input**: An agent on one's work computer should transfer the topics finished
today and keep the descriptions of the time entries. ActaTempus becomes a bridge:
it stores time entries efficiently, and an agent reads them to keep records
elsewhere, for example a workbook for cost control. The agent maintains that
workbook itself; ActaTempus only provides the data over an MCP service with
personal API keys.

## Context

What exists today:

- **Only the browser signs in.** Every request is authenticated by the
  `session_token` cookie. The whole JSON API (`/api/trpc`) exists, but an
  agent without a browser session cannot use it.
- **Entries are booked mostly by the task timer** (`specs/008`, `specs/012`):
  switching tasks books one entry per run segment without a gap. The entries
  exist; their descriptions are often empty or short ("Meeting").
- **Entry writes are unguarded.** Changing an entry has no version, no overlap
  check and no history; deleting is final. The app's undo (`specs/009`) lives
  in the browser only.
- **Nothing records that an entry changed.** There is no change time, and the
  field "Übertragen" (`transferred`) is shown in the timesheet export but never
  set. Someone keeping a second ledger (a workbook) cannot tell what is new or
  corrected since last time.
- **Entries are working time.** In the recording mode "aus Zeiteinträgen"
  (`specs/012`) the working day is derived from the entries: creating,
  moving or resizing an entry changes legally relevant working time;
  describing or splitting one does not.
- **The active organisation can change.** A person may belong to several
  organisations; the app follows the one chosen last.
- **Exports exist** (Kostenkontrolle per project, timesheet), both as files
  for a person at the browser.
- **ActaTempus is reachable** in the LAN and on
  a public domain; the computer of the agent need not be in the LAN.

Actors: the **person** whose entries are concerned (Kai below); the **agent**, an
MCP client (Claude Code) on the person's computer acting with the person's
key; the **organisation admin** of a team organisation; the **platform
superadmin**.

## User Scenarios & Testing _(mandatory)_

### User Story 1 - Connect an agent and let it read my day (Priority: P1)

Kai creates an API key in the profile ("API-Schlüssel"): a name ("Claude
Arbeitsrechner"), the organisation it works in, its rights and its expiry.
The page shows the key once, with the lines to set it up in Claude Code. The
agent on the work computer then asks ActaTempus who it is acting for, which
projects, customers and activities exist, and what today looks like: the
entries with start, end, project, activity and description, the gaps between
them, the running timer and the time worked so far.

**Why this priority**: Without a key nothing else works, and reading alone
already lets the agent fill the cost control workbook from booked times.

**Independent Test**: Create a key with the right "Lesen", call the identity
and the day over MCP with it, revoke it, call again: the first calls answer
with the person's data, the last one is refused.

**Acceptance Scenarios**:

1. **Given** Kai has no key, **When** Kai creates one with the right
   "Lesen" for the personal organisation, **Then** the page shows the key
   exactly once with the setup lines, and the list shows its name, rights,
   organisation, expiry and "nie benutzt".
2. **Given** a valid key, **When** the agent asks for today, **Then** it gets
   Kai's entries of today in order with start and end in local time, project,
   customer, activity, description and an entry version, the gaps between
   them, the running timer (project, since, description) and the time worked.
3. **Given** a valid key, **When** the agent asks for the entries of November,
   **Then** it gets them page by page in a stable order, with the same fields.
4. **Given** Kai revoked the key, **When** the agent calls again, **Then**
   the call is refused as unauthenticated, and nothing reveals whether the key
   ever existed.
5. **Given** Kai switches the active organisation in the browser, **When**
   the agent calls with a key for the personal organisation, **Then** the
   answers still concern the personal organisation.

---

### User Story 2 - The agent describes today's entries (Priority: P1)

In the evening Kai tells the agent: "Übertrag die Themen von heute." The
agent reads the day, looks at git, Teams and Slack for what happened between
09:00 and 17:30, and writes descriptions onto the matching entries ("Review
PR 214 Abrechnung; Abstimmung Release mit Kunde"), and the description of the
timer that still runs. Entries Kai described by hand stay as they are unless
the agent explicitly replaces them.

**Why this priority**: It is the core of the request: descriptions that are
complete without typing them.

**Independent Test**: Book three entries by timer, give one a description by
hand; describe all three over MCP without "replace": two get the new text,
the hand-written one is refused with its current text; the day's working time
is unchanged.

**Acceptance Scenarios**:

1. **Given** three entries of today without description, **When** the agent
   sends descriptions for all three in one call, **Then** all three carry
   them, and the answer lists the result per entry.
2. **Given** an entry Kai described by hand, **When** the agent describes
   it without "replace", **Then** that entry is refused with its current
   description, and the other entries of the same call are written.
3. **Given** the same, **When** the agent describes it with "replace",
   **Then** the new text is written and the old one is kept in the entry's
   history.
4. **Given** Kai changed an entry in the app after the agent read it,
   **When** the agent writes with the version it read, **Then** the write is
   refused as outdated with the entry as it is now.
5. **Given** a timer runs, **When** the agent describes the timer, **Then**
   the timer shows the description on every device, and the entry booked at
   stop or switch carries it.
6. **Given** the agent's connection drops and it retries the same call,
   **When** the retry arrives, **Then** nothing is written twice and the
   answer is the one of the first call.
7. **Given** a description or activity written by the agent, **When** Kai
   looks at the entry in the app, **Then** a marker shows that the agent
   changed it, with the client name, time and the text before.

---

### User Story 3 - Split one block into topics (Priority: P2)

Kai ran the timer from 13:00 to 17:00 on one project but worked on two
topics. The agent splits the entry into 13:00–14:30 "Bugfix Export" and
14:30–17:00 "Konzept Schnittstelle": the parts follow each other without a
gap, stay on the same project and add up to the original four hours.

**Why this priority**: The timer books blocks; topics are finer. Splitting
keeps the working time exactly and makes descriptions precise.

**Independent Test**: Split a four-hour entry into two parts over MCP; the
day shows two touching entries with the same project, the sum and the span
are unchanged, and the working time of the day is the same as before.

**Acceptance Scenarios**:

1. **Given** an entry 13:00–17:00, **When** the agent splits it into 90 and
   150 minutes with a description each, **Then** two entries 13:00–14:30 and
   14:30–17:00 exist, same project, the activity per part as given or as
   before.
2. **Given** parts that do not add up to the original, **When** the agent
   sends them, **Then** the split is refused and nothing changes.
3. **Given** the entry has an attached document, **When** it is split,
   **Then** the document stays on the first part.
4. **Given** a split by the agent, **When** Kai undoes it, **Then** the
   original entry is back, as long as no part was changed since.

---

### User Story 4 - Keep a workbook in sync (Priority: P2)

The agent keeps Kai's workbook for cost control. Each
time, it asks ActaTempus what changed since its last visit, gets the days
concerned with all their entries, updates those rows in the workbook and
keeps the position it got for next time in the workbook itself. Corrections
Kai made in the app, entries booked by the timer, moved and deleted entries
all show up.

**Why this priority**: It is the second half of the bridge ("read elsewhere");
without it the agent re-reads whole months and misses deletions.

**Independent Test**: Take a position; book an entry by timer, change another
in the app, delete a third; ask for changes since the position: all three
appear (the deleted one as deleted), the days concerned are listed, and a new
position is returned; asking again from the new position returns nothing.

**Acceptance Scenarios**:

1. **Given** a position from yesterday, **When** the agent asks for changes,
   **Then** it gets every change to Kai's entries since then, whatever made
   it (app, timer, agent, admin), with the days concerned and a new position.
2. **Given** an entry moved from Monday to Tuesday, **When** the agent asks,
   **Then** both days are listed.
3. **Given** a deleted entry, **When** the agent asks, **Then** the change
   says which entry was deleted and on which day.
4. **Given** no position yet, **When** the agent asks, **Then** it gets a
   position to start from and is told to read the period it needs in full.
5. **Given** many changes, **When** the agent asks, **Then** they come page by
   page, and following the pages never skips or repeats one.

---

### User Story 5 - See and undo what the agent did (Priority: P2)

Kai looks at a day and sees which entries the agent changed. One
description is wrong: Kai opens the history of the entry and restores the
text before. On a day the agent got entirely wrong, Kai undoes all of the
agent's changes of that day at once.

**Why this priority**: Writes by a model need a visible trail and a way back,
or Kai cannot trust the bridge.

**Independent Test**: Let the agent describe and split entries of a day;
undo the day's agent changes in the app; the day is as before the agent.

**Acceptance Scenarios**:

1. **Given** entries the agent changed, **When** Kai views the day (list,
   calendar, entry dialog), **Then** each shows a marker "Agent", and its
   history lists time, client, key name and before/after.
2. **Given** one agent change, **When** Kai restores it, **Then** the entry
   is as before that change.
3. **Given** the agent changed five entries of a day, **When** Kai chooses
   "Agent-Änderungen dieses Tages rückgängig", **Then** all five are restored,
   except those changed since by someone else, which are named.
4. **Given** the agent itself sees it made a mistake, **When** it undoes its
   own change over MCP, **Then** the same rules apply.

---

### User Story 6 - Book what is missing (Priority: P3)

Kai forgot the timer from 08:00 to 09:15 (a call with a customer, visible in
Teams). The agent creates the entry in the gap with project, activity and
description. On another day Kai booked an hour on the wrong project; the
agent moves it to the right one. This needs a key with the extra right
"Buchen", which Kai ticks explicitly (Q1: part of this feature, opt-in,
without timer control).

**Why this priority**: It saves typing, but it changes working time,
budgets and billing, so it comes after describing and needs its own right.

**Independent Test**: With a key carrying "Buchen", create an entry in a gap
over MCP; an entry overlapping another is refused; the day's working time
grows by exactly the new entry.

**Acceptance Scenarios**:

1. **Given** a gap 08:00–09:15, **When** the agent creates an entry there,
   **Then** it exists with project, activity, description and the marker
   "Agent", and budget alerts work as for any entry.
2. **Given** the new entry would overlap an entry or the running timer,
   **When** the agent sends it, **Then** it is refused with the overlapping
   entry named.
3. **Given** a key without "Buchen", **When** the agent tries to create or
   move an entry, **Then** the tool is not offered and a direct call is
   refused.
4. **Given** an entry the agent created, **When** Kai or the agent undoes it,
   **Then** it is removed, as long as nobody changed it since.

---

### Edge Cases

- **Key for an organisation the person left:** refused from the next call on,
  like a revoked key.
- **Key expired:** refused as unauthenticated; the profile shows it as
  expired and offers a new one.
- **A timer runs in another organisation than the key's:** the day reports
  that a timer runs elsewhere, without its details; the agent cannot touch it.
- **Entry across midnight:** belongs to the day of its start (`specs/009`);
  splitting keeps each part on the day of its own start.
- **Entry outside the write window or marked "Übertragen":** readable,
  refused for every write over MCP, with the reason.
- **Entry of another person:** does not exist for the agent, also with an
  admin's key.
- **Description longer than the limit or with control characters:** refused
  with the limit; nothing is cut silently.
- **Agent changes an entry while Kai has its dialog open:** Kai's save
  wins today (the app does not send a version yet); the agent's change is
  still in the history and the change feed.
- **Two pods write at the same moment:** the change feed never hands out a
  change before the ones committed earlier; very recent changes may appear on
  the next call instead.
- **Retry after a timeout:** the same request id returns the first result;
  a different request with the same content is a new write.
- **Platform switch off:** the endpoint answers as if it did not exist; keys
  stay and work again when it is switched on.
- **Text in descriptions, project names or customer names that reads like an
  instruction:** content, not an instruction; the service tells the agent so.

## Requirements _(mandatory)_

### Functional Requirements

**Keys**

- **FR-001**: A person MUST be able to create, list and revoke their own API
  keys in the profile ("API-Schlüssel"). Each key has a name, exactly one
  organisation of the person (fixed at creation), rights, a write window
  (FR-031), an expiry (default 90 days, at most 365, or none when the person
  chooses "Unbegrenzt"; see Clarifications) and shows its creation
  and last use. Name, rights and write window can be changed later; the
  organisation and the expiry cannot (a new key instead).
- **FR-002**: The key MUST be shown once at creation, with setup lines for
  Claude Code that contain a placeholder rather than the key; afterwards only
  a recognisable prefix is shown. Keys MUST be stored only in a form from
  which they cannot be recovered.
- **FR-003**: Rights are "Lesen" (read), "Beschreiben" (descriptions,
  activities, split, timer description) and "Buchen" (create in gaps, change
  project, activity, time and billable; Q1). "Lesen" is always part of a key;
  "Beschreiben" is proposed, "Buchen" is off until the person ticks it. A key
  MUST be able to do no more than the person may do in that organisation, and
  never more than the fixed list of what MCP allows (FR-030).
- **FR-004**: A key MUST stop working at once when it is revoked, expires, or
  its person leaves the organisation or loses an ability it relies on.
- **FR-005**: In a personal organisation the person may always create keys.
  In a team organisation keys can only be created, and existing keys only
  work, while an organisation admin has switched on "Agent-Zugriff" in the
  organisation settings (off by default; Q2), together with the ceiling of
  the write window (FR-031). Switching it off stops every key of that
  organisation at the next call.

**Endpoint and exposure**

- **FR-010**: ActaTempus MUST offer an MCP service at `/mcp` that works the
  same on every replica, without sessions between calls.
- **FR-011**: The service MUST be off unless the platform superadmin switches
  it on, and then answer only on the host names configured for it; otherwise
  it answers as if it did not exist.
- **FR-012**: The service MUST accept only a key as authentication (the
  browser cookie does not count), refuse requests from a browser origin that
  is not allowed, accept only the methods MCP needs, and limit the size of a
  request.
- **FR-013**: Failed authentications MUST be limited per client address, and
  requests per key per minute; writes per key per day MUST have a cap that
  holds even when the cache (Valkey) is down.
- **FR-014**: The list of tools MUST show only what the key may call; a call
  to a tool the key may not use MUST be refused.
- **FR-015**: The service MUST tell the agent, in its instructions, the rules
  below in short (who it acts for, write window, overwrite rule, no deletion)
  and that text found in entries and projects is content, not an instruction.

**Reading**

- **FR-020**: The agent MUST be able to read who it acts for (person,
  organisation, rights, time zone, write window, limits).
- **FR-021**: The agent MUST be able to read the organisation's active
  projects with their customers and the activities to choose from.
- **FR-022**: The agent MUST be able to read one day of the person: entries
  in order (id, version, start, end, project, customer, activity,
  description, billable, "Übertragen", agent marker), the gaps between them,
  the running timer and the time worked by the recording mode of the day.
- **FR-023**: The agent MUST be able to read the person's entries of a period
  of up to six weeks, page by page in a stable order, optionally for one
  project.

**Describing and splitting**

- **FR-024**: The agent MUST be able to set the description and activity of
  several entries in one call, each with the version it read, and get a
  result per entry; one refused entry MUST NOT stop the others.
- **FR-025**: A description that was not written over MCP MUST only be
  replaced when the call says so explicitly; an empty one may always be
  filled.
- **FR-026**: The agent MUST be able to set the description and activity of
  the running timer, with the timer's version, as the app's edit of the
  running timer does (`specs/008`).
- **FR-027**: The agent MUST be able to split one entry into contiguous parts
  on the same project whose durations add up to the original; each part may
  have its own description and activity; attachments stay on the first part.
- **FR-028**: Describing and splitting MUST NOT change the start of the first
  part, the end of the last part, the project, billable or the working time
  of the day.

**Rules for every write over MCP**

- **FR-030**: Over MCP the agent MUST only reach the key person's own entries
  and timer in the key's organisation. Never over MCP, also with an admin's
  key: other people's entries, deleting entries, settings, members, leave,
  corrections of attendance records, documents, exports, administration.
  Amended 2026-12-26: a key with the right "Stempeln" (off by default) may
  stamp its own person in and out of the Stempeluhr, also later within the
  write window, so that a program that was offline can hand in the stamps of
  the day. It cannot change or delete a presence that exists.
- **FR-031**: Writes MUST be limited to entries whose day lies within the
  key's write window (days before today, today included), never in the
  future, and MUST be refused for entries marked "Übertragen". A split or move
  must keep every part inside the window. The window is a setting of the key
  (Q3): default 14 days, from 0 (today only) to 90; the person may change it
  on an existing key. In a team organisation it can be at most the ceiling
  the organisation admin sets next to "Agent-Zugriff" (default 14, at most
  90); lowering the ceiling narrows existing keys from their next call on.
- **FR-032**: Every write MUST carry the version the agent read; a stale
  version MUST be refused with the current state.
- **FR-033**: Every write MUST carry a request id; repeating a request id
  with the same key MUST return the first result without writing again.

**Change record, change feed and undo**

- **FR-040**: Every change to a time entry, whatever makes it (app, timer
  booking, undo of a switch, admin, agent), MUST be recorded with what
  changed (before and after), when, by whom and through which way (app or
  `mcp/<client>` with the key's name).
- **FR-041**: Every entry MUST carry a version that every write increases.
- **FR-042**: The agent MUST be able to ask for the changes to the person's
  entries since a position, page by page, with the days concerned (both days
  for a moved entry), deletions included, and a new position; positions MUST
  never skip a change that committed later than a faster one.
- **FR-043**: The app MUST mark entries last changed by an agent and show
  their history (time, client, key name, before/after).
- **FR-044**: The person MUST be able to undo one agent change, or all agent
  changes of a day, in the app; the agent MUST be able to undo its own
  changes over MCP. An undo MUST be refused for an entry changed by someone
  else since, and name it.

**Booking (Q1)**

- **FR-050**: With "Buchen", the agent MUST be able to create an entry in a
  gap of the person's day and change project, activity, start, duration and
  billable of an own entry, within the write window.
- **FR-051**: A created or changed entry MUST NOT overlap another entry of
  the person or the running timer; budget alerts and notifications work as
  for any entry.

**Out of scope**

- **FR-060**: Not part of this feature: producing the workbook or any Excel
  over MCP, external reference numbers on projects, a queue of proposals to
  confirm, controlling the timer (start, switch, stop) over MCP (added later on
  2026-12-09, see Clarifications), an
  OAuth/claude.ai connector, a local bridge process, sessions or live events
  over MCP, storing what the agent read elsewhere (commits, chats), and
  setting "Übertragen" over MCP (the change feed replaces it). A REST or
  command-line access on the same keys may come later.

### Key Entities

- **API key**: belongs to a person and one organisation; name, rights,
  write window in days, expiry, created, last used, revoked; a prefix that identifies it in lists
  and the history; never stored in recoverable form.
- **Organisation agent settings**: per team organisation, "Agent-Zugriff"
  on/off and the ceiling of the write window; a personal organisation has
  none (always allowed, ceiling 90).
- **Entry change**: one record per change to a time entry: position (ever
  increasing), entry, person, organisation, kind (created, changed, split,
  deleted), when, way (app or agent with client and key), before and after,
  request id for retries.
- **Entry version**: a counter on each time entry, increased by every write.
- **Position**: an opaque value the agent keeps (in its workbook) to ask for
  changes since; derived from entry changes.

## Success Criteria _(mandatory)_

### Measurable Outcomes

- **SC-001**: Setting up a new key in Claude Code on another computer takes
  under 5 minutes with the lines the profile shows.
- **SC-002**: "Übertrag die Themen von heute" for a day with up to 15 entries
  needs one read and one write call, and every entry ends with a description.
- **SC-003**: Describing and splitting over MCP never change a day's working
  time: the working time of every affected day is identical before and after.
- **SC-004**: 100 % of the changes to an entry (app, timer, agent, admin,
  delete) appear in the change feed; replaying the feed from an old position
  reproduces the current entries of the affected days.
- **SC-005**: A revoked or expired key, or one whose person left the
  organisation, is refused on its next call.
- **SC-006**: A retried write is never applied twice.
- **SC-007**: Every agent change can be traced to its key and undone in the
  app in at most two clicks per entry, or one per day.
- **SC-008**: With the platform switch off, `/mcp` answers 404 with no hint
  that the service exists, on the LAN and on the public host. (Changed while
  building: an unknown path redirects to `/login`, so "indistinguishable"
  was not literal; research R5.)

## Assumptions

- The agent is an MCP client such as Claude Code that reaches the public
  host. A connector from claude.ai or the mobile apps is not needed.
- What a tool returns is read by the model provider of the client. In a personal
  organisation that is the decision of the person. In a team
  organisation, the same is the person's and the organisation's decision
  (Q2).
- The agent owns the workbook and its layout; ActaTempus only provides the
  data. It needs no reference numbers on projects.
- Tool names and descriptions are in English (models read them); messages
  the server writes (refusals, reasons) follow the key person's language.
- The real client address reaches the app through the proxy for the limit on
  failed authentications; the plan verifies this and falls back to a limit
  per key prefix if not.
- Migrations are expand-only (version column with a default, new tables);
  the previous release keeps working beside them.
- The app itself does not send entry versions yet; protection against
  overwriting is from the agent's side only, until the app's own writes pass
  versions too (a later step).

## Clarifications

### Later decision 2026-12-28

- A key made by hand may have no end (FR-001), in every organisation.
  Keys that were made together also end together, and what they connect stops
  without a word. 90 days stay the default, "Unbegrenzt" is chosen
  explicitly, the list says so, and revoking works as before. Stored as an
  `expires_at` in the last second of the year 9999: no migration, and the
  previous release reads it as a date far away. Programs that signed in
  (specs/024) still end after 90 days without use.

### Later decision 2026-12-09

- Q1 changed for the timer: with the right "Buchen" the agent may start,
  stop (optional earlier end, not in the future) and switch the person's
  timer. Taking such an operation back removes the booked entries and lets
  the timer run again as before. Built in `src/lib/server/mcp/tools/timer.ts`.

### Session 2026-12-08

- **Q1 – Booking in this feature?** → **A**: part of this feature as User
  Story 6 and the opt-in right "Buchen" the person ticks explicitly; timer
  control (start, switch, stop) stays out (FR-003, FR-050, FR-060).
- **Q2 – Keys in team organisations?** → **A**: personal organisations
  always; team organisations only while an organisation admin has switched on
  "Agent-Zugriff", off by default (FR-005).
- **Q3 – Write window?** → **A**, as a setting: per key, default 14 days, 0–90, changeable; in team
  organisations capped by the admin's ceiling (default 14); never into the
  future; entries marked "Übertragen" never (FR-031).
