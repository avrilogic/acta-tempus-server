# UI contract (specs/015)

German texts, English in `en.ts`.

## Key dialog (`ApiKeyDialog`)

- Right "Stammdaten" (checkbox, off): "Kunden, Projekte und Tätigkeiten
  anlegen und ändern". Shown only where `masterdataAllowed`.
- Write window in a personal organisation: switch "Unbegrenzt" (on for a new
  key) above the number of days; with it on the number field is hidden.
  Hint: "Nie in die Zukunft, nie an übertragene Einträge."
- Key list: "Schreibfenster: unbegrenzt" or "N Tage" as before.

## Marker

`AgentMarker` (compact) next to the name of a customer card, a project card,
the project page title and an activity row whose `agentVia` is set.

## History (`MasterDataHistory`)

In the edit dialog of a project, a customer and an activity, below the form,
like `EntryHistory`: collapsed unless an agent changed the row; each row
"wann · wer (App / Agent <Schlüssel>) · was" with the changed fields before →
after; "Rückgängig" on an agent operation that is still revertible
(`data-testid="md-history-revert"`). After an undo the dialog closes and the
page data reloads.

## Live

Every member's open page reloads its data after a master-data change in the
organisation (event `masterdata`).
