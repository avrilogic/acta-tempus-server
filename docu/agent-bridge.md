# Agents over MCP

ActaTempus offers an MCP service at `/mcp`. An agent such as Claude Code on
another computer reads the person's day, writes descriptions, splits blocks
into topics, follows a change feed for a workbook elsewhere and, with an
extra right, books what is missing. It acts for **one person in one
organisation** and only on that person's own entries.

Spec, plan and contracts:
[specs/013-agent-bridge](../specs/013-agent-bridge/spec.md). The service is the crate
`backend/crates/mcp`; it speaks the MCP revision 2026-07-28 and the older ones with
`initialize`, over HTTP and without sessions.

## Switching it on

1. **Hosts.** `/mcp` answers only on the host names in `MCP_HOSTS`
   (comma list; default `localhost`, `127.0.0.1`, `::1`), for example
   `MCP_HOSTS=zeit.example.com`. Helm: `config.mcpHosts`
   (empty → `ingress.host`).
2. **Platform switch.** _Plattform → Einstellungen_ → "MCP-Dienst (/mcp) einschalten".
   Off by default; while off, `/mcp` answers `404 Not Found` and the keys stay.
3. **Team organisations.** An org admin switches on "Agent-Zugriff" under
   _Einstellungen_ and sets the ceiling of the write window (default 14 days,
   at most 90). Off again stops every key of that organisation at its next
   call. Personal organisations need nothing: there a key may have a window
   of up to 90 days or none at all ("Unbegrenzt", specs/015).
4. **Client address (optional).** 20 wrong keys in 15 minutes lock out for the rest
   of that time. Behind a proxy the app sees only the proxy, so they are counted per
   key prefix. With `ADDRESS_HEADER=x-forwarded-for` and `XFF_DEPTH=1` (only when the
   proxy sets the header for every request) they are counted per client address.

The other settings are `MCP_ORIGINS`, `MCP_REQUESTS_PER_MINUTE` (120 per key),
`MCP_WRITES_PER_DAY` (500 per key) and `MCP_REPORTS_PER_DAY` (20 per key):
[docker.md](docker.md#configuration). All limits are counted in PostgreSQL and hold
for all replicas together.

## Connecting a program

_Profil → Programme_ (`/profile/api-keys`) shows the address, `https://zeit.example.com/mcp`.
A program that knows MCP with a sign-in needs nothing else: it opens the browser, the person
signs in and clicks "Erlauben" (specs/024).

- **Claude** (web, desktop, phone): <https://claude.ai/customize/connectors>, add a custom
  connector, enter the address. Anthropic's servers call it, so it must be reachable from the
  internet.
- **ChatGPT**: under Plugins, add a custom MCP server with the same address. It must be reachable
  from the internet, too.
- **Claude Code**: `claude mcp add --transport http actatempus https://zeit.example.com/mcp`,
  then `/mcp` in Claude Code and sign in.
- **ActaTempus Desktop** signs in the same way, from its settings.

Every connection has a name of its own, so several devices can be told apart, and can be
changed or disconnected one by one. It is a key as described below, with the write window of
the organisation, and ends when it has not been used for 90 days.

For the sign-in `ORIGIN` must be set, and a proxy in front must pass `/mcp`, `/oauth/` and
`/.well-known/` on to the program.

## Keys

For scripts and programs without that sign-in: _Profil → Programme → API-Schlüssel_: name, organisation (fixed),
rights, write window (0–90 days back, at most the organisation's ceiling;
in a personal organisation also "Unbegrenzt", the default for new keys),
validity (30, 90, 180 or 365 days, or "Unbegrenzt": it works until it is
revoked; 90 days is the default). The key (`atk_<16 hex>_<43 characters>`)
is shown **once**, with the setup lines below; the app stores only its
SHA-256. A person has at most 20 active keys.

| Right             | Tools                                                                                                                                               |
| ----------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| Lesen             | `whoami`, `get_day`, `list_entries`, `list_changes`, `list_projects`, `get_project`, `list_customers`, `list_activities`                            |
| Beschreiben       | `describe_entries`, `describe_timer`, `split_entry`, `revert_change`                                                                                |
| Buchen            | `create_entry`, `update_entry`, `start_timer`, `stop_timer`, `switch_timer`, `revert_change` (opt-in, off by default)                               |
| Stempeln          | `clock_in`, `clock_out`, and `clock` in `get_day` (opt-in, off by default)                                                                          |
| Vom Rechner lesen | `get_computer_day` (opt-in, off by default; specs/025)                                                                                              |
| Stammdaten        | `create_customer`, `update_customer`, `create_project`, `update_project`, `create_activity`, `update_activity`, `revert_change` (opt-in; specs/015) |

A key can never do more than its person may do in that organisation, and
never reaches other people's entries, deleting entries, corrections of
attendance, leave, exports, settings, members or keys — also not with an admin's key. Of
documents it can only add one to an own entry ("Files for an entry").

With "Buchen" the agent also steers the person's timer:
`start_timer` (now or up to 24 hours back), `stop_timer` (optionally at an
earlier `end`, never in the future) and `switch_timer` (to another project
from the same second). Booking works as in the app, one entry per run
segment. `revert_change` and the day undo take such an operation back
completely: the booked entries go, the timer runs again as before (or, after
a start, is gone) — refused when the timer changed in between. The previous
timer is kept per operation in `agent_timer_ops`
(`backend/crates/entries/src/agent_timer.rs`, tools in
`backend/crates/mcp/src/tools/timer.rs`).

With "Stempeln" a program stamps its person in and out of the Stempeluhr:
`clock_in` and `clock_out`, now or at an earlier `at` inside the key's write
window. That is for a program that was offline, such as ActaTempus Desktop: it
sends the stamps of the day when it has a connection again. The rules are those
of the app: only where working time comes from the Stempeluhr, one open
presence per day, no two presences at the same time, and a timer that runs ends
with the stamp and is booked. An undo does not exist for stamps; the person
corrects them under _Arbeitszeit_ (`backend/crates/mcp/src/tools/clock.rs`).

## The day at the computer

With "Vom Rechner lesen" an agent asks what its person did at the computer
(`get_computer_day`, specs/025). ActaTempus Desktop answers, when it runs, is
connected for the same organisation and its switch "Agenten dürfen meinen Tag
lesen" is on. ActaTempus hands both on and keeps nothing. A computer that is connected
with the switch off is named too, with a hint for the person: a program that signed in as
"ActaTempus Desktop …" and called within the last five minutes.

A program that gives out a day keeps a request open, with its key as Bearer:

- `POST /mcp/computer/wait`: `200` with `{ "id", "day", "by" }` as soon as an agent asks
  (`by` is the name of its connection), `204` after 45 seconds without a question. Then it
  asks again. It counts as there for 75 seconds.
- `POST /mcp/computer/answer` with
  `{ "id", "blocks": [{ "start", "end", "minutes", "topic", "projectId", "project",
"activityId", "description", "windows": [{ "program", "title", "minutes" }] }] }` or
  `{ "id", "error": "nothing" | "failed" }`, within 12 seconds: `204`, or `404` when nobody
  waits any more. At most 256 KB, 200 blocks and 12 windows in each; longer text is cut.

## Files for an entry

With "Buchen" a program puts a file to an own entry, such as the picture that
ActaTempus Desktop sends along with a booking. A file has no place in the JSON of a
tool, so it has an address of its own, with the same key and the same gates:

```bash
curl -H "Authorization: Bearer $ACTA_TEMPUS_KEY" -F "file=@bild.jpg;type=image/jpeg" \
  https://zeit.example.com/mcp/entries/<id>/documents
```

The answer is `{ "id": … }` of the document, which then lies at the entry like
one uploaded by hand. The write window and "Übertragen" hold as for every write,
size and storage as for every upload. Taking the booking back removes the files
that came with a key along; one that a person attached keeps the entry
(`changed_since`). A refusal is `{ "error", "message" }` or
`{ "message" }`.

## Setup in Claude Code with a key

Store the key in an environment variable on that computer (`ACTA_TEMPUS_KEY`)
and add to the project's `.mcp.json`:

```json
{
  "mcpServers": {
    "acta-tempus": {
      "type": "http",
      "url": "https://zeit.example.com/mcp",
      "headers": { "Authorization": "Bearer ${ACTA_TEMPUS_KEY}" }
    }
  }
}
```

Or in one line: `claude mcp add --transport http acta-tempus https://zeit.example.com/mcp --header "Authorization: Bearer <SCHLÜSSEL>"`.
The keys page shows both lines for the address it was opened on.

## Master data (specs/015)

"Stammdaten" is offered only where the person manages customers, projects and
activities (solo owners, org admins) and is checked again on every call.
Updates change only the fields passed; a create with a name that exists
(trimmed, any case; a project per customer) is refused with `duplicate`;
nothing is deleted (archive a project with status `done`). Every change, from
the app or an agent, is one row in `master_data_changes` with before and
after; the edit dialogs show it as **Verlauf**, and the agent's rows carry the
marker. `revert_change` (or "Rückgängig" in the dialog) takes an agent's
operation back while the rows are as it left them; a row it created goes only
while nothing uses it (`referenced` names projects, entries, timers,
documents, screenshots).

## Rules of every write

- Only inside the key's **write window** (days back, today included), never
  in the future, never on entries marked "Übertragen".
- Every write carries the **version** the agent read; a stale one is refused
  with the current entry.
- Every write carries a **`requestId`**; the same id with the same key returns
  the first answer and writes nothing (`mcp_requests`).
- A description written by a person is replaced only with `replace: true`
  (`describe_entries`, `split_entry`).
- Every write answers with an **`operationId`**; `revert_change` takes the
  key's own operation back while nobody changed the entries since.
- Bookings (`create_entry`, `update_entry`) never overlap another entry of the
  person (in any organisation) or the running timer.

## What the person sees

- The marker **"Agent"** on entries an agent changed last (dashboard, `/time`,
  calendar week and month, entry dialog); the tooltip names the client.
- The **Verlauf** in the entry dialog (and "Verlauf…" in the entry menu):
  every change with time, who (person, timer, or the agent with its key's
  name) and before → after; "Wiederherstellen" takes an agent's change back.
- **"Agent-Änderungen dieses Tages rückgängig"** in the calendar's day menu
  (month, and the all-day row of the week): takes back the agent's operations
  of that day, newest first, and names entries someone changed since.

## Reports to the developers (specs/014)

With _Plattform → Einstellungen_ → "Meldungen von Agenten über MCP" on, every key (also a
read-only one) gets the tool `report_issue`: an agent sends a short report
while it works — a tool failed (`bug`), something would help (`idea`), or
anything else (`note`) — with an optional call and answer, and gets a number
back at once. People send one with "Fehler melden" in the user menu, if that is
switched on, with a screenshot if they like (at most 20 a day). Spec and contracts:
[specs/014-agent-reports](../specs/014-agent-reports/spec.md).

- **Limits:** title one line ≤ 120 characters, text ≤ 4000, arguments and
  answer ≤ 16000 each as text; `MCP_REPORTS_PER_DAY` sends per key in 24
  hours (default 20), apart from the write budget. Too long is refused with
  the limit, never cut.
- **Same report again:** the same kind and title (case and spacing aside)
  from the same key counts on the earlier report (`2×`, the new text
  attached) and opens it again when it was closed. A retry with the same
  `requestId` returns the first answer.
- **Masked before storing:** API keys (`atk_…` keeps only its prefix), Bearer
  tokens and fields named like secrets (`password`, `token`, `secret`, …).
- **Read and handled** by the platform admins under _Plattform → Meldungen_
  (`/admin/agent-reports`): open / done / discarded, a note, copy as
  Markdown, delete. Agent text is shown as plain text, never as markup; the
  Markdown copy fences it and starts with a line saying it is unchecked
  content. Each new or reopened report notifies the platform admins; the nav
  counts the open ones. Closed reports go after 180 days.
- **The person** sees what they and their agents reported on _Profil_
  (without the developer's note), with the developers' answers from
  postgate.
- **postgate (optional, specs/016):** with `POSTGATE_URL` and `POSTGATE_KEY`
  (an API key `pgk_…` of the tool in postgate,
  Tools → ActaTempus → Create key) each report goes to postgate's inbox,
  with the screenshot and the agent's call as context; a repeat is appended
  there (`repeat`), which opens a done or declined ticket again. Nothing
  reaches Gitea by itself: **a person checks the report in
  postgate for personal data (edits the text, blacks out the screenshot)
  and forwards it to Gitea by hand.** Developers' agents see a report only
  after that forward. One replica reads postgate's feed (a PostgreSQL advisory
  lock; `WatchUpdates`, `PullUpdates` each minute as the fallback; cursor in
  `platform_settings` `agentReports.postgateCursor`): a reply notifies the
  reporter and shows under their report, a status sets the report's
  (`DONE` → done, `DECLINED` → discarded, `NEW`/`OPEN` → open), a forward
  stores the issue link, a deletion discards the report (a repeat then
  starts a new one). The status buttons in ActaTempus stay local. The
  forward runs from a job table after the commit, with back-off (1, 2, 4 …
  60 minutes) while postgate is down; the agent never waits for it. Without
  the two settings reports stay in ActaTempus. Moving to another postgate
  tool or a reset postgate: delete the cursor row first.

## The change log

Every write to a time entry — app, timer, agent, undo — goes through
`backend/crates/entries/src/entry_store.rs`: it takes the person's advisory lock, bumps
`version`, sets or clears `agent_via` and appends one `entry_changes` row per
entry (before and after, way, key, `op_id`, `revert_of`). Never write
`time_entries` anywhere else: the change feed and the undo rely on it.

`list_changes` hands out positions (`c<seq>`); with the per-person lock, the
order of one person's rows is their commit order, so following positions
never skips a change, also with several replicas. A workbook keeps the last
`nextCursor`, asks for the changes since and re-reads the listed days.

## Testing without Claude

The MCP Inspector (`npx @modelcontextprotocol/inspector`) connects with the
transport "Streamable HTTP", the URL `…/mcp` and the header
`Authorization: Bearer <key>`. A plain `curl` works too: `POST /mcp` with
`Content-Type: application/json`, `Accept: application/json, text/event-stream`,
`MCP-Protocol-Version: 2025-06-18` and a JSON-RPC body such as
`{"jsonrpc":"2.0","id":1,"method":"tools/list"}`.

Tests: `backend/crates/mcp/tests/mcp.rs` (service, keys, both generations of
clients), `webui/e2e/mcp.spec.ts` (every tool, and reports with a fake postgate on
port 4199), `webui/e2e/agent.spec.ts` (keys page, marker, history, undo of a day),
`webui/e2e/agent-reports.spec.ts` (admin page, profile card); the rules have theirs
in `backend/crates/rules/src/agent/`.
