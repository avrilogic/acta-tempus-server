# Data Model: Reports go to postgate instead of Gitea

Migration `drizzle/0012_postgate_reports.sql`, expand only.

## `agent_reports` (new columns)

| Column                | Type         | Meaning                                                           |
| --------------------- | ------------ | ----------------------------------------------------------------- |
| `postgate_ticket`     | text null    | postgate's `ticket_id`, set by the job `create`                   |
| `postgate_number`     | integer null | postgate's number (`#N` in postgate)                              |
| `postgate_deleted_at` | bigint null  | epoch ms of the `DELETED` update; such a report is never repeated |

`gitea_issue` and `gitea_url` stay: old reports keep their Gitea issue, and
a `FORWARDED` update writes its `issue_url` into `gitea_url` (the number
after `/issues/` into `gitea_issue`, when there is one). Index
`agent_reports_postgate_ticket_idx` on `postgate_ticket`.

## `agent_report_jobs`

The check on `action` gains `append`. The runner knows `create` and
`append`; any other action (left from the Gitea forward) is deleted without
a call.

## `agent_report_updates` (new)

What postgate told ActaTempus about a report.

| Column      | Type                                     | Meaning                                                   |
| ----------- | ---------------------------------------- | --------------------------------------------------------- |
| `id`        | bigserial PK                             |                                                           |
| `report_id` | text → `agent_reports` on delete cascade |                                                           |
| `seq`       | bigint                                   | the feed's sequence                                       |
| `kind`      | text                                     | `reply`, `status`, `forwarded`, `deleted` (check)         |
| `status`    | text null                                | the local status after it (`open`, `done`, `discarded`)   |
| `text`      | text null                                | reply or status message, plain text                       |
| `author`    | text null                                | the postgate member who wrote it                          |
| `issue_url` | text null                                | with `forwarded`                                          |
| `at`        | bigint                                   | epoch ms, postgate's `created_at` (else the time applied) |

Index `(report_id, at)`. Not stored: a `STATUS` that changes nothing locally
and has no text.

## `platform_settings`

- `agentReports.postgateCursor` → `{ "seq": <last applied seq> }`, created
  with `0` when missing.
- `agentReports.giteaSync` is no longer read (left as it is).

## Settings

| Variable       | Default | Meaning                                          |
| -------------- | ------- | ------------------------------------------------ |
| `POSTGATE_URL` | —       | postgate's base URL, e.g. `http://postgate:8790` |
| `POSTGATE_KEY` | —       | the tool's API key `pgk_…` (secret)              |

The forward is on only with both set. `REPORTS_GITEA_*` are no longer read.
