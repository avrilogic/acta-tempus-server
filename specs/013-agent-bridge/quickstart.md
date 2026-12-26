# Quickstart: validating the agent bridge

## Prerequisites

- `make deps` (PostgreSQL :5433, Valkey :6379), `npm run dev` or the e2e
  server on 4173 (`docu`/memory: start by hand, warm up).
- The platform switch on: Admin → Einstellungen → "MCP-Dienst" (superadmin
  `superadmin`), or the e2e setup through `account`/admin procedures.
- `MCP_HOSTS` unset (local names only) in development.

## Automated

```powershell
E2E_BASE_URL=http://localhost:1 npx playwright test e2e/agent-rules.spec.ts   # pure rules
E2E_BROWSER_CHANNEL=chrome npx playwright test e2e/mcp.spec.ts e2e/agent.spec.ts e2e/api.spec.ts
E2E_BASE_URL=http://localhost:3100 npx playwright test e2e/mcp.spec.ts         # cluster: feed order, retries
npm run check; npm run lint
```

## Scenarios

| #   | Do                                                                                                                              | Expect                                                                                   |
| --- | ------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------- |
| Q1  | Platform switch off; `POST /mcp`                                                                                                | 404, body `Not Found`                                                                    |
| Q2  | Switch on; `POST /mcp` with `Host: evil.example`                                                                                | 404                                                                                      |
| Q3  | `POST /mcp` with `Origin: https://evil.example`                                                                                 | 403                                                                                      |
| Q4  | Profile → API-Schlüssel → new key "Test", rights Lesen + Beschreiben                                                            | key shown once with setup lines; list shows "nie benutzt"                                |
| Q5  | MCP client with the key: `tools/list`                                                                                           | 9 tools without `create_entry`/`update_entry`                                            |
| Q6  | `whoami`, `get_day` for a day with three timer entries                                                                          | person, org, zone, window 14; entries, gaps, worked time equal to `/attendance`          |
| Q7  | `describe_entries` for the three, one with a hand-written text, no `replace`                                                    | two ok, one `human_text` with its current text; working time unchanged                   |
| Q8  | Same call again with the same `requestId`                                                                                       | identical answer, no new change rows                                                     |
| Q9  | Change an entry in the app, then describe it with the old version                                                               | `stale` with the current entry                                                           |
| Q10 | `split_entry` 13:00–17:00 into 90 + 150 min                                                                                     | two touching entries, same project, sum 4 h; app shows both with "Agent"                 |
| Q11 | Entry dialog → Verlauf → Wiederherstellen on the split                                                                          | original entry back; the feed lists both operations                                      |
| Q12 | Deployment: send a bad key from outside 21 times                                                                                | 429 after 20 per client address; another client is not blocked (proves `ADDRESS_HEADER`) |
| Q13 | `list_changes` without cursor, then book a timer entry, edit one, delete one, call again                                        | first: position + hint; second: all three (deleted as `deleted`), days listed            |
| Q14 | Key with "Buchen": `create_entry` in a gap; then overlapping                                                                    | created with marker; overlap refused naming the entry                                    |
| Q15 | Entry of 20 days ago (window 14)                                                                                                | readable, every write `window`                                                           |
| Q16 | Revoke the key; call again                                                                                                      | 401                                                                                      |
| Q17 | Team org: member creates a key while "Agent-Zugriff" is off                                                                     | organisation not selectable; admin switches it on → allowed; off again → key answers 401 |
| Q18 | Browser open on the dashboard while the agent describes                                                                         | entries update without reload (`entries` event)                                          |
| Q19 | Two pods (`make cluster`): two describes of different entries of one person at the same moment, then `list_changes` from before | both appear once, in commit order; replay reproduces the entries                         |

## Setup on the work computer (after deploy)

1. Profile → API-Schlüssel → "Neuer Schlüssel" (personal organisation,
   Lesen + Beschreiben, 14 days, 90 days validity).
2. Store the key in an environment variable `ACTA_TEMPUS_KEY` on that machine.
3. Add the `.mcp.json` lines shown on the page (or `claude mcp add …`).
4. In Claude Code: "Welche Einträge habe ich heute?" → `get_day`.
