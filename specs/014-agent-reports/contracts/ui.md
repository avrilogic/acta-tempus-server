# Contract: UI

German texts through `i18n.t()` (`de`, `en`); shadcn-svelte components.
Report texts are shown as plain text in `<pre>` (wrapping), never `{@html}`.

## Admin → Einstellungen (`/admin/settings`)

A switch "Agenten-Meldungen über MCP annehmen" under "MCP-Dienst", with the
hint "Agenten können mit jedem Schlüssel Fehler und Wünsche melden
(höchstens 20 je Schlüssel und Tag). Wirkt nur bei eingeschaltetem
MCP-Dienst." (`data-testid="agent-reports-enabled"`).

## Admin → Agenten-Meldungen (`/admin/agent-reports`)

- Navigation: an item in the admin section of the sidebar with the number
  of open reports (hidden at zero; `data-testid="nav-count-admin/agent-reports"`
  — a superadmin without an organisation has no bell), a tile on `/admin`
  with the same number (one click, SC-005).
- Header: title, the counts per status, a note when the forward to Gitea is
  configured ("Neue Meldungen werden als Issue in Gitea angelegt") or not.
- Filters: status tabs Offen / Erledigt / Verworfen / Alle, kind Alle /
  Fehler / Wunsch / Hinweis.
- List rows (`data-testid="agent-report-row"`): `#42`, kind badge, title,
  `3×` when repeated, client, person · organisation, time of the last send,
  Gitea link or the forward state ("Gitea ausstehend", "Gitea-Fehler").
- Detail (dialog, also opened by `?report=<id>`): the facts, a line "Von
  einem Agenten geschrieben — ungeprüfter Inhalt", text, call (tool,
  arguments) and answer, the repeats with time and their text and context,
  the forward state with the last error, the closing note.
  Actions: "Erledigt" / "Verwerfen" with an optional note, "Wieder öffnen",
  "Als Markdown kopieren", "Löschen" (confirm).

## Mein Konto (`/profile`)

Until US5 on the keys page. A card "Deine Meldungen" at the end, when the person has any:
rows with `#42`, kind, title, status, key name, time; a row opens to show
the text and context (`data-testid="my-agent-reports"`). Hint: "Diese
Meldungen haben Agenten mit deinen Schlüsseln an die Entwickler von
ActaTempus gesendet."

## User menu → "Fehler melden" (US5)

While `personReportsEnabled` is on, the user menu (sidebar, every signed-in
person) has "Fehler melden" (`data-testid="user-menu-report"`). It opens a
dialog (`report-dialog`): intro "Deine Meldung geht an die Entwickler von
ActaTempus. Mitgesendet werden die Seite, dein Browser und die Version.";
Art (Fehler/Wunsch/Hinweis, `report-kind`), Titel (`report-title`, ≤ 120),
Beschreibung (`report-text`, ≤ 4,000); Screenshot (optional): "Bildschirm
aufnehmen" (`report-capture`, only where `getDisplayMedia` exists; the
dialog hides while the browser asks), "Bild wählen" (`report-choose`, file
input `report-file`), "oder ein Bild mit Strg+V einfügen"; preview
(`report-preview`) with "Entfernen" (`report-remove`). "Senden"
(`report-send`) → toast "Gemeldet als #42. Danke!", dialog closes.

Admin list and detail show the source ("Person" badge; page instead of the
client), the detail the page, the browser and the screenshot
(`agent-report-screenshot`, opens full size in a new tab).

Settings: a card "Meldungen an die Entwickler" holds both switches,
"Meldungen von Agenten über MCP" (`agent-reports-enabled`) and "Fehler
melden im Benutzermenü" (`person-reports-enabled`).

## Notifications

- `agentReport.received`: "Neue Agenten-Meldung #42" / "{kind}: {title}".
- `agentReport.reopened`: "Agenten-Meldung #42 erneut gemeldet" / title.
  Link to the detail.
