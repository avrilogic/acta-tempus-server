# Contract: UI

German texts (de), English in `en`. Test ids in brackets.

## Profile → "API-Schlüssel" (`/profile/api-keys`)

- Tab in the profile navigation after "Organisationen".
- Intro: one sentence what a key is for ("Damit ein Agent wie Claude Code
  deine Einträge lesen und beschreiben kann.") and a link to the setup guide.
- When the platform switch is off: a notice "Der MCP-Dienst ist auf dieser
  Plattform ausgeschaltet." (keys can still be managed).
- List [`api-key`]: name, prefix `atk_1a2b…`, organisation, rights as chips
  (Lesen, Beschreiben, Buchen), "bis X Tage zurück", expiry, "zuletzt benutzt
  vor …" / "nie benutzt", state (aktiv, abgelaufen, widerrufen, inaktiv: "Org
  hat Agent-Zugriff aus" / "keine Mitgliedschaft"). Actions: "Bearbeiten",
  "Widerrufen" (confirm).
- "Neuer Schlüssel" [`api-key-new`] opens `ApiKeyDialog`:
  - Name (required).
  - Organisation (select; only allowed ones; a disabled one says why).
  - Rechte: "Lesen" (checked, disabled), "Beschreiben" (checked),
    "Buchen" (unchecked) with one line each on what it allows.
  - "Schreibfenster (Tage zurück)" (number 0–90, default 14, capped with a hint
    "Deine Organisation erlaubt höchstens N Tage").
  - "Gültig für" 30 / 90 (default) / 180 / 365 Tage / Unbegrenzt.
- After creating, `ApiKeyCreated` [`api-key-created`]: the key in a read-only
  field with "Kopieren" [`api-key-copy`], the warning "Wird nur jetzt
  angezeigt", and the setup lines (`.mcp.json` with `${ACTA_TEMPUS_KEY}`,
  the `claude mcp add` line with a placeholder) for this address.
- Inputs follow the password-manager rule (`noFill()`); the key field too.

## Settings → card "Agent-Zugriff" (`/settings`, team organisations)

- Switch "Agenten dürfen über API-Schlüssel auf eigene Einträge zugreifen"
  [`org-agent-access`], off by default.
- "Schreibfenster für Agenten (Tage zurück)" (0–90, default 14)
  [`org-agent-window`].
- One line: "Ausschalten beendet alle Schlüssel dieser Organisation sofort."

## Admin → Einstellungen

- Switch "MCP-Dienst (/mcp)" [`admin-mcp-enabled`] with "Antwortet nur auf
  die Hosts aus MCP_HOSTS."

## Marker and history on entries

- `AgentMarker` [`agent-marker`]: a small badge "Agent" (robot icon) on
  entries with `agentVia` — in the dashboard's today list, the week grid
  (`/time`), the calendar week and month, the entry dialog. Tooltip: "Vom
  Agenten geändert (<client>)"; the key's name is in the history.
- Entry dialog: section "Verlauf" [`entry-history`] (collapsed when the entry
  has no agent change): rows "08.12. 18:02 · Agent Claude Arbeitsrechner ·
  Beschreibung: „…" → „…"", each with "Wiederherstellen"
  [`entry-history-restore`] when revertible; a refused restore names the
  later change.
- Calendar day menu (week and month, the existing day context menu): item
  "Agent-Änderungen dieses Tages rückgängig" [`agent-revert-day`], only when
  the day has agent changes; toast with the count and the skipped entries.
  _Built:_ in the month's day menu and the week's all-day row menu, shown when
  an entry of the day carries the marker; it asks first (the undo itself
  cannot be taken back in the app).
- The entry menu (`EntryMenuItems`) gets "Verlauf…" [`entry-menu-history`]
  when the entry has history (`version` > 0; entries from before the change
  log have none); it opens the dialog with the history expanded. A restore
  closes the dialog (its fields are stale) and says "Wiederhergestellt.".
