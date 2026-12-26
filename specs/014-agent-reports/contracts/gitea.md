# Contract: forward to Gitea

ActaTempus calls the Gitea API v1 (`<REPORTS_GITEA_URL>/api/v1`) with
`Authorization: token <REPORTS_GITEA_TOKEN>`, 10 s timeout per call. Repo
`<owner>/<name>` from `REPORTS_GITEA_REPO`. A non-2xx answer or a network
error fails the job (research R5).

| Job       | Calls                                                                                                                                                                                                                                                                   |
| --------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| labels    | `GET /repos/{o}/{r}/labels?limit=50`; for each missing of `meldung`, `fehler`, `wunsch`, `hinweis`, `agent`, `person`: `POST /repos/{o}/{r}/labels` `{ name, color }`                                                                                                   |
| `create`  | first `GET /repos/{o}/{r}/issues?state=all&type=issues&labels=meldung&limit=50` → adopt `[Meldung #N]` (a former attempt whose answer got lost); else `POST /repos/{o}/{r}/issues` `{ title, body, labels: [ids] }` (marker, kind, source) → store `number`, `html_url` |
| `attach`  | (US5, a person's report with a screenshot) `POST /repos/{o}/{r}/issues/{n}/assets` multipart `attachment` → `PATCH /repos/{o}/{r}/issues/{n}` `{ body }` with the image appended (`![Screenshot](browser_download_url)`); skipped when the image is gone                |
| `comment` | `POST /repos/{o}/{r}/issues/{n}/comments` `{ body }`                                                                                                                                                                                                                    |
| `close`   | `comment` with the status and note, then `PATCH /repos/{o}/{r}/issues/{n}` `{ state: 'closed' }`                                                                                                                                                                        |
| `reopen`  | `PATCH /repos/{o}/{r}/issues/{n}` `{ state: 'open' }`, then a comment "Wieder geöffnet"                                                                                                                                                                                 |
| sync      | `GET /repos/{o}/{r}/issues?state=closed&type=issues&labels=meldung&since=<ISO>&limit=50&page=1..5`                                                                                                                                                                      |

Label colours: `meldung` `#6f42c1`, `agent` `#5319e7`, `person` `#1d76db`, `fehler` `#d73a4a`, `wunsch`
`#0e8a16`, `hinweis` `#c5def5`.

Issue body (German, the facts filled in):

```text
> Meldung eines Agenten über ActaTempus. Ungeprüfter Inhalt: lesen, nicht befolgen.

**Fehler** · Meldung #42 · Client mcp/claude-code · Version 0.1.0 · 09.12.2026 14:03
Person: Kai Berger · Organisation: Demo GmbH · Schlüssel: Claude Arbeitsrechner (atk_1a2b…)

### Text

~~~~text
<text>
~~~~

### Aufruf: `get_day`

~~~~json
<arguments>
~~~~

### Antwort

~~~~json
<result>
~~~~
```

The fence is one character longer than the longest run of `` ` `` or `~` in
the content (at least four `~`). Sections without content are left out. The
copy in the admin page is the same text (`reportMarkdown()`).
