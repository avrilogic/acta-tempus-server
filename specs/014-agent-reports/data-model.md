# Data model: Reports from agents

One additive migration `0009_agent_reports.sql` (`npm run db:generate`):
three new tables, no change to existing ones. The previous release ignores
them (constitution III, expand only). Epoch-ms columns are `bigint`
(`epochMs()`); ids from `newId()`.

## `agent_reports`

| Column        | Type                      | Notes                                               |
| ------------- | ------------------------- | --------------------------------------------------- |
| `id`          | text PK                   | `newId('rep')`                                      |
| `number`      | serial, unique            | shown as `#42`; the issue title prefix              |
| `kind`        | text, check               | `bug` \| `idea` \| `note` (Fehler, Wunsch, Hinweis) |
| `title`       | text                      | ≤ 120, one line, masked                             |
| `title_key`   | text                      | normalised title for repeats (research R3)          |
| `text`        | text                      | ≤ 4,000, masked                                     |
| `tool`        | text null                 | tool the agent called, ≤ 100                        |
| `arguments`   | text null                 | as sent or JSON, ≤ 16,000, masked                   |
| `result`      | text null                 | the answer the agent got, ≤ 16,000, masked          |
| `status`      | text, check, `'open'`     | `open` \| `done` \| `discarded`                     |
| `note`        | text null                 | closing note, ≤ 2,000                               |
| `closed_at`   | bigint null               | set on done/discarded, cleared on reopen            |
| `closed_by`   | text null → users         | `set null`; null also for "closed in Gitea"         |
| `user_id`     | text null → users         | the key's person; `set null`                        |
| `key_id`      | text null → api_keys      | `set null`                                          |
| `org_id`      | text null → organizations | `set null`                                          |
| `person_name` | text                      | stored at the first send (FR-003)                   |
| `org_name`    | text                      |                                                     |
| `key_name`    | text                      |                                                     |
| `key_prefix`  | text                      | `atk_<lookup>`                                      |
| `client`      | text                      | `mcp/<client>` (013 R14)                            |
| `app_version` | text                      | `APP_VERSION`                                       |
| `count`       | integer, default 1        | sends including the first (FR-005)                  |
| `created_at`  | bigint                    | first send                                          |
| `last_at`     | bigint                    | newest send                                         |
| `gitea_issue` | integer null              | issue number once created                           |
| `gitea_url`   | text null                 | the issue's `html_url`                              |

Indexes: `(status, last_at)` for the list, `(user_id, created_at)` for the
person's view, `(key_id, title_key)` for repeats, `(closed_at)` for pruning,
`(gitea_issue)` for the Gitea sync.

States: `open` → `done` | `discarded` (developer, or `done` by the Gitea
sync) → `open` (developer reopens, or a repeat). Deleted by the developer or
180 days after `closed_at`.

### Added with US5 (people's reports)

| Column            | Type                                   | Notes                                                       |
| ----------------- | -------------------------------------- | ----------------------------------------------------------- |
| `source`          | text not null default `'agent'`, check | `agent` \| `person`                                         |
| `page`            | text                                   | person: path and query (≤ 500, URL characters only)         |
| `browser`         | text                                   | person: user agent from the request (≤ 300, plain)          |
| `screenshot_type` | text                                   | `image/png` \| `image/jpeg` \| `image/webp`; null: no image |
| `screenshot_size` | integer                                | bytes (≤ 5 MB)                                              |
| `key_name`        | now nullable                           | null for a person's report                                  |
| `key_prefix`      | now nullable                           | null for a person's report                                  |

A person's report: `key_id` null, `client` `web`, `count` stays 1 (never
merged), no rows in `agent_report_sends`. The image lives in `storage`
under `reports/<id>`; deleting or pruning the report deletes it.

## `agent_report_sends`

One row per accepted call (first send and repeats); retries with the same
request id add none.

| Column                        | Type                   | Notes                                                    |
| ----------------------------- | ---------------------- | -------------------------------------------------------- |
| `id`                          | text PK                | `newId('rps')`                                           |
| `report_id`                   | text → agent_reports   | `cascade`                                                |
| `key_id`                      | text null → api_keys   | `set null`                                               |
| `request_id`                  | text                   | ≤ 64                                                     |
| `at`                          | bigint                 |                                                          |
| `repeat`                      | boolean                | false for the first send                                 |
| `text`                        | text null              | a repeat's text; null for the first (it is the report's) |
| `tool`, `arguments`, `result` | text null              | a repeat's context                                       |
| `reopened`                    | boolean, default false | this repeat opened a closed report                       |
| `answer`                      | jsonb                  | the tool's answer, returned again on retry               |

Unique `(key_id, request_id)`; indexes `(key_id, at)` for the daily cap and
`(report_id, at)` for the history.

## `agent_report_jobs`

What still has to reach Gitea (research R5). Written only while the forward
is configured.

| Column       | Type                 | Notes                                                          |
| ------------ | -------------------- | -------------------------------------------------------------- |
| `id`         | bigserial PK         | order of a report's jobs                                       |
| `report_id`  | text → agent_reports | `cascade`                                                      |
| `action`     | text, check          | `create` \| `attach` (US5) \| `comment` \| `close` \| `reopen` |
| `body`       | text null            | comment text (repeat, closing note)                            |
| `attempts`   | integer, default 0   |                                                                |
| `next_at`    | bigint               | due time                                                       |
| `last_error` | text null            | shown in the detail view                                       |
| `created_at` | bigint               |                                                                |

Indexes: `(next_at)`, `(report_id, id)`.

## Platform settings

- `agentReportsEnabled: boolean`, default false, in `PlatformSettings` (the
  switch "Agenten-Meldungen", FR-010).
- `personReportsEnabled: boolean`, default false: "Fehler melden im
  Benutzermenü" (US5, FR-041).
- Row `agentReports.giteaSync` = `{ at: <epoch ms> }`: the five-minute slot of
  the Gitea sync (research R7); not a setting, ignored by `sanitize()`.

## Configuration (`config.ts`)

| Variable              | Default | Meaning                                              |
| --------------------- | ------- | ---------------------------------------------------- |
| `MCP_REPORTS_PER_DAY` | 20      | reports per key in 24 hours (FR-006)                 |
| `REPORTS_GITEA_URL`   | —       | Gitea base URL, e.g. `https://gitea.example.com`     |
| `REPORTS_GITEA_REPO`  | —       | `owner/name`, e.g. `you/acta-tempus`                  |
| `REPORTS_GITEA_TOKEN` | —       | token with issue and label rights on that repository |

The forward is on only when all three `REPORTS_GITEA_*` are set. With an
internal CA the container needs `NODE_EXTRA_CA_CERTS`.
