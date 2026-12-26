# Quickstart: validate reports from agents

## Prerequisites

- `make deps`; the e2e server on 4173 against `acta_tempus_e2e`, started as
  `playwright.config.ts` does, with its env: `MCP_WRITES_PER_DAY=40`,
  `MCP_REPORTS_PER_DAY=6`, `REPORTS_GITEA_URL=http://localhost:4199`,
  `REPORTS_GITEA_REPO=you/acta-tempus`, `REPORTS_GITEA_TOKEN=e2e`. The tests
  start a fake Gitea on 4199 themselves.
- `E2E_BROWSER_CHANNEL=chrome` where Playwright's browser cannot be
  downloaded.

## Automated

| File                             | Covers                                                                                                                                                               |
| -------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `e2e/agent-report-rules.spec.ts` | limits, control characters, context text, masking, title key, Markdown fences                                                                                        |
| `e2e/mcp.spec.ts` (014 block)    | switch, listing per key, send, retry, repeat, reopen, cap, masking, both eras, notification, Gitea create/comment/close/reopen, outage and catch-up, closed in Gitea |
| `e2e/api.spec.ts`                | `agentReports.*`: superadmin only, filters, status, remove, `mine` scoped                                                                                            |
| `e2e/agent-reports.spec.ts`      | browser: settings switch, admin list and detail, close with note, copy, profile card                                                                                 |

## Manual (Q1–Q6)

1. **Q1 Switch**: _Admin → Einstellungen_, MCP-Dienst on, "Agenten-Meldungen"
   off → `tools/list` of any key has no `report_issue`; on → it has.
2. **Q2 Send**: with a read-only key, `tools/call report_issue` with
   `{requestId:"r1", kind:"bug", title:"Test", text:"…"}` → `number`; the
   same call again → the same answer; `requestId:"r2"` → `repeated: true,
count: 2`.
3. **Q3 Developer**: the bell shows "Neue Agenten-Meldung #N"; _Admin →
   Agenten-Meldungen_ lists it; close with a note; it leaves "Offen".
4. **Q4 Gitea** (real, optional): set `REPORTS_GITEA_*` on a dev server to a
   test repository; send → an issue `[Agent #N] …` with labels; close in the
   app → issue closed with the note; close the issue in Gitea → report
   "Erledigt" within ten minutes.
5. **Q5 Person**: the key's person sees the report under _Profil →
   API-Schlüssel_; another person does not.
6. **Q6 Secrets**: a text containing the key itself is stored as
   `atk_<lookup>_***`.
