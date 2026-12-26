# Contract: ActaTempus → postgate

The contract is postgate's `proto/postgate/v1/report.proto`; this page says
which parts ActaTempus uses and how it fills them. Connect protocol with
JSON (plan R1), `Authorization: Bearer <POSTGATE_KEY>`.

## SubmitReport (job `create`)

| Field        | From the report                                                                                                                           |
| ------------ | ----------------------------------------------------------------------------------------------------------------------------------------- |
| `requestId`  | `id`                                                                                                                                      |
| `externalId` | `id`                                                                                                                                      |
| `kind`       | `bug` → `KIND_BUG`, `idea` → `KIND_IDEA`, `note` → `KIND_NOTE`                                                                            |
| `source`     | `agent` → `SOURCE_AGENT`, `person` → `SOURCE_PERSON`                                                                                      |
| `title`      | `title` (≤ 120)                                                                                                                           |
| `text`       | `text` (≤ 4000)                                                                                                                           |
| `reporter`   | `{ ref: user_id, name: person_name }` (≤ 200 each)                                                                                        |
| `client`     | `client` (`mcp/<client>` or `web`)                                                                                                        |
| `appVersion` | `app_version`                                                                                                                             |
| `page`       | `page` (person)                                                                                                                           |
| `browser`    | `browser` (person)                                                                                                                        |
| `context`    | `report` (`#<number>`), `organisation`, `key` (`name (atk_…)`), `tool`, `arguments`, `result` — only the non-empty ones, masked as stored |
| `screenshot` | the stored image, base64 (person)                                                                                                         |

Answer: `ticketId`, `number` → `postgate_ticket`, `postgate_number`;
`duplicate` changes nothing.

## AppendToReport (job `append`)

`requestId` = `<report id>/<job id>`, `externalId` = report id, `repeat` =
true, `text` = the repeat as plain text:

```text
Erneut gemeldet (3×) · 09.12.2026 14:03

<text>

Aufruf: <tool>
<arguments>

Antwort:
<result>
```

Arguments and answer are cut so the whole stays ≤ 20,000 characters.

## Feed

`WatchUpdates { after: <cursor> }` (stream), fallback `PullUpdates { after,
limit: 100 }` until the answer has fewer than 100. Mapping in spec FR-008.

## Errors

| Code                                                                                                        | Job                              |
| ----------------------------------------------------------------------------------------------------------- | -------------------------------- |
| network, `unavailable`, `unauthenticated`, `resource_exhausted`, `internal`, `unknown`, `deadline_exceeded` | retry after 1, 2, 4 … 60 minutes |
| `invalid_argument`, `already_exists`                                                                        | retry after a day, error shown   |
| `not_found` (append)                                                                                        | job dropped                      |
