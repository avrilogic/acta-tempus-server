# Contract: `report_issue` on `/mcp`

Gates, keys, protocol eras and shapes as in
[013 contracts/mcp.md](../../013-agent-bridge/contracts/mcp.md).

## Availability

Listed for **every** key (also "Lesen" only) while the platform setting
"Agenten-Meldungen" (`agentReportsEnabled`) is on; otherwise neither listed
nor callable (unknown tool). `tools/list` stays sorted by name.

Instructions, one more line while on:

> If a tool fails, answers something you did not expect, or something would
> help you, send a short report with report_issue; it goes to the developers
> of ActaTempus. Include only the personal data the report needs.

## `report_issue`

Title "Report an issue to the ActaTempus developers". Annotations:
`readOnlyHint: false`, `destructiveHint: false`, `idempotentHint: true`,
`openWorldHint: true`.

Input:

```text
{
  requestId: string (1–64)        a fresh id per report; a retry returns the first answer
  kind: "bug" | "idea" | "note"   bug: a tool failed or answered wrong;
                                  idea: something missing that would help;
                                  note: anything else (unclear description, docs)
  title: string                   one line, ≤ 120 characters
  text: string                    ≤ 4,000: what happened, what you expected
  tool?: string                   the tool you called (≤ 100)
  arguments?: any JSON            the arguments you sent (≤ 16,000 as text)
  result?: any JSON               the answer you got (≤ 16,000 as text)
}
```

Strings are stored as sent; other values as JSON with two-space indent.
Keys and tokens are masked before storing (research R4). Lengths are checked
by the rules, not by the schema (a too-long text is a refusal with the
limit, as in 013).

Output:

```text
{ ok: true, number: 42, id: "rep_…", repeated: false, count: 1,
  status: "open", message: "Gemeldet als #42. Die Entwickler von ActaTempus lesen die Meldung." }
{ ok: true, number: 42, id: "rep_…", repeated: true, count: 3,
  status: "open", message: "Schon bekannt als #42 (3×); der neue Text ist angehängt." }
| Refusal  reason ∈ "invalid" | "limit"
```

- `invalid`: kind unknown, title empty / longer than 120 / more than one
  line, text empty / longer than 4,000, a context longer than 16,000, control
  characters. `message` names the limit.
- `limit`: `MCP_REPORTS_PER_DAY` sends of this key in 24 hours (default 20).
  Not counted against the 500 writes of 013, nor they against it.
- `repeated: true`: an open report of this key with the same kind and title
  exists (or a closed one, which is opened again).
- A refusal is a tool error (`isError: true`) with `structuredContent`, as
  for the whole-call refusals of 013.

The tool reads, changes and closes nothing else; it does not write
`mcp_requests` or `entry_changes`.
