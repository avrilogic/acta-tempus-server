# Contract: tRPC `agentReports.*`

Router `src/lib/server/trpc/routers/agent-reports.ts`, covered by
`e2e/api.spec.ts`. Texts are returned as stored; the client shows them as
plain text only.

## Superadmin (`procedureWith('admin:access')`)

### `agentReports.list`

Input `{ status?: 'open' | 'done' | 'discarded' | 'all' (default 'open'),
kind?: 'bug' | 'idea' | 'note' }`. Output:

```text
{ reports: [{ id, number, kind, title, status, count, client, personName,
              orgName, keyName, createdAt, lastAt, giteaIssue, giteaUrl,
              forward: 'none' | 'pending' | 'failed' | 'done' }],
  counts: { open, done, discarded },
  forwardConfigured: boolean }
```

Newest `lastAt` first, then `number`; at most 200. `forward`: `pending` with
jobs not yet tried or retried without error, `failed` with a `last_error`,
`done` with an issue and no jobs, `none` otherwise.

### `agentReports.get`

Input `{ id }`. Output: every column of the report (without `title_key`),
plus `closedByName`, `sends: [{ at, repeat, reopened, text, tool, arguments,
result }]` (oldest first) and `jobs: [{ action, attempts, nextAt, lastError
}]`. 404 when unknown.

### `agentReports.setStatus`

Input `{ id, status: 'open' | 'done' | 'discarded', note?: string (≤ 2,000)
}`. `done`/`discarded` set `closed_at`, `closed_by`, `note`; `open` clears
them. With the forward: a `close` job (with the note) or a `reopen` job.
Output `{ ok: true }`. Never waits for Gitea.

### `agentReports.remove`

Input `{ id }`. Deletes the report, its sends and jobs. The Gitea issue
stays. Output `{ ok: true }`.

## Every signed-in person (`authedProcedure`)

### `agentReports.mine`

Output `{ reports: [{ id, number, kind, title, status, keyName, createdAt,
lastAt, count, text, tool, arguments, result }] }`: the reports whose
`user_id` is the caller, newest first, at most 50. Notes of the developer are
not included.
