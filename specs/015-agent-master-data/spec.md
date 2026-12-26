# Feature Specification: Agents manage master data; no write window in a personal organisation

**Feature Branch**: `015-agent-master-data` (work happens on `main`; the name labels the folder)

**Created**: 2026-12-11

**Status**: Built 2026-12-11; spec reviewed by Fable, Q1–Q2 answered (B, B)

**Input**: Why is there a limit of 90 days for agents in a personal
organisation, and is one needed there at all? Besides, MCP tools to manage
customers, projects and activities.

## Context

Since specs/013 an agent reads and writes
a person's time entries over the MCP service with a personal key. It names
projects and activities only by what already exists: when a new customer or
project comes up, the person has to open the app, create it and come back. The
agent cannot set a project's budget, billable default or customer either.

Each key has a **write window**: the number of days before today the agent
may write in (specs/013 FR-031, Q3). Default 14, at most 90. In a team
organisation the admin sets a ceiling; a personal organisation has a fixed
ceiling of 90. The window limits what a confused agent can damage in a team,
where past months may be invoiced and the admin answers for them. In a
personal organisation the person is the admin: the window only stands in
the way, for example when the agent should tidy up a quarter.

This feature lets an agent manage the organisation's **master data**
(customers, projects, activities) under a new opt-in right, with the same
safety net as entries (idempotent writes, budget, history, undo, marker),
and drops the window in personal organisations.

## User Scenarios & Testing _(mandatory)_

### User Story 1 - No write window in my personal organisation (Priority: P1)

Kai's agent should fix the entries of last quarter. Today it is refused for
every day older than the key's window (at most 90 days). In a personal
organisation Kai sets the key's window to "unbegrenzt", and the agent may
write on every past day. It still never writes into the future and never
touches an entry marked "Übertragen".

**Why this priority**: It removes a limit people hit today with a small
change, independent of the master-data tools.

**Independent Test**: In a personal organisation, set a key's window to
"unbegrenzt" and change an entry from 200 days ago over MCP; it succeeds. An
entry marked "Übertragen" and a booking that ends in the future are still
refused. `whoami` reports the window as unlimited.

**Acceptance Scenarios**:

1. **Given** a key of a personal organisation with the window "unbegrenzt",
   **When** the agent changes an own entry from 200 days ago, **Then** the
   change is made and logged like any other.
2. **Given** the same key, **When** the agent creates an entry that ends
   after now, or changes an entry marked "Übertragen", **Then** it is refused
   with the same reasons as today.
3. **Given** a person creating a key in a personal organisation, **When** the
   key dialog opens, **Then** the window is preset to "unbegrenzt"; the
   person may still choose a number of days (0 = today only).
4. **Given** a key of a personal organisation created before this feature,
   **When** the feature is rolled out, **Then** it keeps its number of days
   until the person changes it on the keys page.
5. **Given** a team organisation, **When** a member creates or changes a key,
   **Then** nothing changes: the window is 0–90 days and at most the admin's
   ceiling.

---

### User Story 2 - The agent reads customers, projects and activities (Priority: P1)

Kai asks the agent "Which projects of Ampere Systems are still open, and how
much of the budget is left?". With any key (right "Lesen") the agent lists
the organisation's customers, projects and activities with their details.

**Why this priority**: The agent needs these details to choose the right
project when it books and to answer questions; the writes of Story 3 build on
it.

**Independent Test**: With a key carrying only "Lesen", list customers,
projects (filtered by customer and status) and activities; the values match
the app's projects, customers and activities pages.

**Acceptance Scenarios**:

1. **Given** a key with "Lesen", **When** the agent lists projects, **Then**
   it gets each project as today (title, customer name, status, billable
   default, activities) plus the customer's ID, budget hours, booked hours
   (all-time, as on the projects page), the lead's name and the description;
   existing callers of the project list keep working unchanged.
2. **Given** a key with "Lesen", **When** the agent lists projects of one
   customer or with one status, **Then** only those are returned.
3. **Given** a key with "Lesen", **When** the agent lists customers or
   activities, **Then** it gets all of the organisation (customer: name,
   short name, city, colour, number of projects; activity: name, colour),
   sorted by name.
4. **Given** an organisation with many projects or long descriptions,
   **When** the agent lists them, **Then** the answer stays within the size
   limit of the service and says how to get the rest (next page or a single
   project's full description).

---

### User Story 3 - The agent creates and changes master data (Priority: P2)

Kai tells the agent "We start a new project 'Portal relaunch' for Ampere
Systems, 120 hours budget, billable". With the new right "Stammdaten" the
agent creates the project and books today's work on it. Later it renames a
customer, changes a project's budget, sets a finished project to
"Abgeschlossen" and adds an activity "Workshop".

**Why this priority**: It removes the round trip to the app, but needs
Story 2 and the safety net of Story 4.

**Independent Test**: With a key carrying "Stammdaten", create a customer, a
project for it and an activity, change each once, and set the project to
"Abgeschlossen"; the app pages show the result, and nothing is deleted.

**Acceptance Scenarios**:

1. **Given** a key with "Stammdaten", **When** the agent creates a project
   with title, customer, budget hours and billable default, **Then** the
   project exists with status "Aktiv" and can be booked on at once.
2. **Given** a key with "Stammdaten", **When** the agent changes some fields
   of a project, customer or activity, **Then** only those fields change;
   fields it does not name keep their value. Changing a project's billable
   default does not change existing entries.
3. **Given** a key with "Stammdaten", **When** the agent sends a value that
   breaks a rule of FR-022, **Then** the write is refused and names the
   field and the rule.
4. **Given** a key with "Stammdaten", **When** the agent creates a customer,
   project or activity whose name already exists, **Then** it is refused and
   names the existing row (FR-025).
5. **Given** any key, **When** the agent wants to remove a customer, project
   or activity, **Then** there is no tool for it: a project ends with the
   status "Abgeschlossen" or "Pausiert"; customers and activities are removed
   only in the app.
6. **Given** a key without "Stammdaten", **When** the agent calls a
   master-data write, **Then** the tool is not offered, and a direct call is
   refused.
7. **Given** two writes with the same `requestId`, **When** the second
   arrives (also on another pod), **Then** it returns the first answer and
   writes nothing.

---

### User Story 4 - See and undo what the agent changed in master data (Priority: P2)

The agent renamed the wrong customer. Kai sees on the customers page that
the agent changed it last (the robot marker), opens its history and takes the
change back. The agent can also take back its own change with
`revert_change`.

**Why this priority**: Master data is shared by every entry and report; a
wrong change must be visible and reversible, as it is for entries.

**Independent Test**: Let the agent change a project and create a customer;
the projects and customers pages show the marker, the history lists both
with before and after, and each can be taken back from the app and with
`revert_change`.

**Acceptance Scenarios**:

1. **Given** a row the agent changed last, **When** Kai opens its page,
   **Then** the row carries the agent marker naming the client, and its
   history shows every change of the row, in the app and by agents (who, app
   or agent with client and key, when, values before and after; Q2).
2. **Given** an agent's change nobody changed since, **When** Kai or the
   agent takes it back, **Then** the row returns to its state before; the
   undo is itself logged.
3. **Given** a row changed or deleted since the agent's change (in the app or
   by another agent),
   **When** someone tries to take the agent's change back, **Then** it is
   refused and says so.
4. **Given** a customer, project or activity the agent created, **When** its
   creation is taken back, **Then** it is removed only while nothing refers to
   it (FR-033); otherwise the undo is refused and says what refers to it.
5. **Given** a projects, customers or activities page open for any member of
   the organisation, in another tab or on another device, **When** the agent
   changes a row, **Then** the page shows the change without a reload.

---

### Edge Cases

- **Same name twice**: see FR-025; a retry with a new `requestId` does not
  create a duplicate. The app keeps allowing duplicates as today.
- **Status of a project with a running timer**: setting it to "Pausiert" or
  "Abgeschlossen" is allowed; the timer keeps running and books as usual
  (the app behaves the same).
- **Customer of a project changed**: existing entries keep their project;
  reports by customer follow the project's new customer, as in the app.
- **Budget lowered below the booked hours**: allowed; as in the app, the
  budget alert comes with the next booking, not with the change.
- **Lead**: the agent sees the lead's name; it may set the key's own person
  as lead or clear the lead, and never names other people.
- **Rights shrink**: a key with "Stammdaten" of a person who loses the
  ability to manage master data stops offering the writes from its next call
  on; the key keeps working for the rest.
- **Write budget**: master-data writes count in the key's daily write budget
  together with entry writes; the refusal names the limit.
- **Window and master data**: master data has no day; the write window does
  not apply to it.
- **Text from the agent and in master data**: names and descriptions are
  plain text, shown without markup. Text in projects, customers and
  activities is content for the agent, never an instruction (the service's
  instructions say so). In a team organisation a colleague's description may
  try to steer an admin's agent; the marker and the history show every agent
  change to everyone who sees the row, and each can be taken back.
- **Rolling update**: while pods of the previous release still run, a key
  with an unlimited window is treated there as at most 90 days, never more.
- **Undo of a creation while someone books on it**: the check that nothing
  refers to the row and its removal happen as one step; a booking or timer
  started in between makes the undo fail, never lose the booking.

## Requirements _(mandatory)_

### Functional Requirements

**Write window (Story 1)**

- **FR-001**: In a personal organisation a key's write window MUST offer
  "unbegrenzt" (every past day) besides 0–90 days; new keys there MUST be
  preset to "unbegrenzt"; existing keys keep their number.
- **FR-002**: Every write MUST stay refused when it ends in the future or
  touches an entry marked "Übertragen", whatever the window.
- **FR-003**: Team organisations MUST keep today's rules (0–90 days, at most
  the admin's ceiling).
- **FR-004**: `whoami` MUST report an unlimited window explicitly (no number
  of days and a flag saying it is unlimited); the keys page shows
  "unbegrenzt".
- **FR-005**: During a rolling update, a pod of the previous release MUST NOT
  treat an unlimited window as more than 90 days.

**Reading master data (Story 2)**

- **FR-010**: With "Lesen", the agent MUST be able to list projects (filter by
  customer and status), customers and activities with the fields of Story 2.
  The existing project list keeps its fields and order and gains the new
  ones.
- **FR-011**: The agent MUST see what every member of the organisation sees
  in the app (all projects, customers and activities with booked hours), and
  nothing of other organisations.
- **FR-012**: Lists MUST stay within the service's answer size: long
  descriptions are shortened in lists, and large lists come in pages.

**Writing master data (Story 3)**

- **FR-020**: A new key right "Stammdaten" MUST exist next to "Lesen",
  "Beschreiben" and "Buchen"; it is off until the person ticks it.
- **FR-021**: Who may tick "Stammdaten": in a personal organisation always;
  in a team organisation only a person who may manage customers, projects
  and activities there (today the organisation admins), while the
  organisation's "Agent-Zugriff" is on (Q1). Each write MUST be checked
  against the person's abilities in the organisation at the time of the
  call.
- **FR-022**: With "Stammdaten", the agent MUST be able to create and change:
  - customers: name (required, 1–200 characters), short name (1–10
    characters; when empty, derived from the name), city (up to 100
    characters), colour (`#RRGGBB`);
  - projects: title (required, 1–200 characters), customer (of the same
    organisation, or none), status ("Aktiv", "Pausiert", "Intern",
    "Abgeschlossen"), budget hours (a finite number ≥ 0; 0 = no budget),
    billable default, lead (edge case "Lead"), description (up to 5,000
    characters);
  - activities: name (required, 1–100 characters), colour (`#RRGGBB`).

  Changes are partial: fields not named keep their value.

- **FR-023**: The app's forms MUST apply the same rules, including that a
  project's customer and lead belong to the organisation (today the app does
  not check this), and derive a customer's short name and initials the same
  way on create and change.
- **FR-024**: No tool MUST delete a customer, project or activity.
- **FR-025**: An agent's create MUST be refused when a row with the same name
  exists in the organisation, compared without surrounding spaces and without
  case (project: same title for the same customer, or both without one);
  creates of different keys in one organisation are checked one after the
  other, so two agents cannot both pass.
- **FR-026**: Every master-data write MUST carry a `requestId`, return the
  first answer for a repeated one, and count in the key's daily write budget.

**History, marker, undo (Story 4)**

- **FR-030**: Every change of a customer, project or activity MUST be logged
  — from the app's pages, the onboarding, the default activities of a new
  organisation and agents alike (Q2) — with who (person; app, or agent with
  client and key), when, kind (created, changed, deleted, undone) and the
  values before and after. A change one delete causes on other rows (a
  removed customer leaves its projects without customer) is logged on those
  rows too.
- **FR-031**: Rows an agent changed last MUST carry the agent marker in the
  app until someone changes them in the app; the history of a row MUST be
  viewable by everyone who sees the row on the projects, customers and
  activities pages.
- **FR-032**: An agent's master-data change MUST be undoable from the app (by
  whoever may edit the row) and by the agent with `revert_change` (own
  operations of the key, also with a key that has "Stammdaten" but neither
  "Beschreiben" nor "Buchen"), while the row was not changed or deleted
  since; the undo is logged.
- **FR-033**: Undoing a creation MUST remove the row only while nothing
  refers to it — customer: a project; project: an entry, a running timer, a
  document, a screenshot; activity: an entry, a running timer — checked and
  removed in one step; otherwise refuse and name what refers to it.
- **FR-034**: After a master-data write, open pages of every member of the
  organisation MUST show it without a reload, also when the write ran on
  another replica.

**Unchanged**

- **FR-040**: Over MCP an agent still never deletes or edits other people's
  entries, settings, members, leave, attendance, documents or exports; time
  entries are still written only through the one write path of specs/013.

### Changes to specs/013

- **FR-003 (rights)**: a fourth right "Stammdaten" (FR-020).
- **FR-030 (what an agent never does)**: managing customers, projects and
  activities becomes allowed with "Stammdaten"; all other admin abilities
  still never reach the service.
- **FR-031 (write window)**: unlimited in personal organisations (FR-001).
- **Service instructions**: they say today that the agent works only on the
  person's own time entries; with "Stammdaten" they name master data as well
  and repeat that text in master data is content, not instruction.

### Key Entities

- **API key** (specs/013): gains the right "Stammdaten" and, in a personal
  organisation, a write window that may be unlimited.
- **Master-data change**: one record per change of a customer, project or
  activity, in the app or by an agent: which row, kind, when, person, way
  (app or agent with client and key), values before and after, the operation
  it belongs to and the one it takes back.
- **Customer, project, activity**: gain who changed them last (app or agent
  with client) for the marker.

## Success Criteria _(mandatory)_

### Measurable Outcomes

- **SC-001**: In a personal organisation, an agent changes an entry older
  than 90 days after Kai set the key's window to "unbegrenzt" once.
- **SC-002**: Kai asks the agent to set up a new customer with a project and
  book on it; it is done in one conversation without opening the app.
- **SC-003**: Every master-data change made by an agent shows the marker on
  an open page within 5 seconds and can be taken back in two clicks.
- **SC-004**: No customer, project or activity is ever deleted over MCP
  except by undoing the agent's own creation while nothing refers to it; no
  entry or running timer is lost through an agent.
- **SC-005**: A retried write (same `requestId`) never creates a second row;
  two agents creating the same name at once create one row.

## Assumptions

- Every member of an organisation sees all its projects, customers and
  activities with booked hours in the app today; the agent sees the same.
- Project statuses stay those of the app; bookable are "Aktiv" and "Intern"
  (specs/013).
- Activity icons are out of scope: the app has no icon picker yet.
- The agent cannot name other people as lead; it does not list members.
- Removing customers and activities stays in the app; an archived state for
  them is a feature of its own.
- Existing keys of personal organisations keep their window until the person
  changes it.
- Tool names and descriptions are English like the existing tools; the UI is
  German.

## Clarifications

### Session 2026-12-11

- Q1: Is "Stammdaten" also for team organisations? → B: yes, for people who
  may manage customers, projects and activities there, with "Agent-Zugriff"
  on (FR-021).
- Q2: Which history? → B: every change, in the app and by agents (FR-030,
  FR-031). Undo stays for agent changes (FR-032); app changes are corrected
  in the app.

### Review 2026-12-11 (Fable)

Taken over from the review: the validation rules are stated (the app checks
only required fields today, and not that a customer or lead belongs to the
organisation); activity icons left out; visibility as for every member; lead
by name, partial changes; name check for agents only, serialised per
organisation; references for undoing a creation listed and checked in one
step; the existing `list_projects` extended, not replaced, with paging;
budget alert only with the next booking; team organisations keep their
window; rolling-update rule for the unlimited window; `revert_change` also
with "Stammdaten" alone; changes to specs/013 listed.
