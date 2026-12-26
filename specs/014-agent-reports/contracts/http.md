# Contract: HTTP endpoints for people's reports (US5)

A file body, so HTTP endpoints rather than tRPC (CLAUDE.md). Both need a
session; the switch `personReportsEnabled` gates sending only.

## `POST /api/reports`

`multipart/form-data`:

| Field        | Required | Rule                                                           |
| ------------ | -------- | -------------------------------------------------------------- |
| `kind`       | yes      | `bug` \| `idea` \| `note`                                      |
| `title`      | yes      | one line, ≤ 120 characters after trimming                      |
| `text`       | yes      | ≤ 4,000 characters                                             |
| `page`       | no       | path and query of the page; cleaned, ≤ 500; ignored if no path |
| `screenshot` | no       | one file, ≤ 5 MB, PNG, JPEG or WebP by its first bytes         |

The browser is taken from the request's `User-Agent`, never from the form.

| Answer | When                                                                   |
| ------ | ---------------------------------------------------------------------- |
| 200    | `{ ok: true, id, number, message }`                                    |
| 400    | `{ ok: false, reason: 'invalid', message, … }`; a non-image: message   |
| 401    | not signed in                                                          |
| 404    | the switch is off                                                      |
| 413    | screenshot larger than 5 MB                                            |
| 429    | `{ ok: false, reason: 'limit', message, limit: 20 }` (per person/24 h) |

## `GET /api/reports/[id]/screenshot`

The image with its stored type, `Content-Disposition: inline`,
`X-Content-Type-Options: nosniff`, `Cache-Control: private, max-age=300`.
For superadmins and the person who sent the report; anyone else, a report
without an image or a missing file: 404. Works while the switch is off.
