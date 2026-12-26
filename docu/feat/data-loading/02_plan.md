# Data loading — Plan

Status: implemented · Last updated: 2026-10-03 · Spec: [`01_spec.md`](01_spec.md)

---

## 1. Approach

A shared query helper for organisation-scoped entries with an optional date
window. The layout uses 90 days. Reports get a `+page.server.ts` with a range.
Projects and customers read a `SUM(durationSec)` map from a small server
helper instead of the layout list.

## 2. Affected parts

| Location                                        | Change                                           |
| ----------------------------------------------- | ------------------------------------------------ |
| `src/lib/server/db/schema.ts`                   | indexes                                          |
| `src/lib/server/entries-query.ts`               | new: organisation-scoped load + spent-by-project |
| `src/routes/+layout.server.ts`                  | 90-day window + helper                           |
| `src/routes/auswertung/+page.server.ts`         | new: range load                                  |
| `src/routes/auswertung/+page.svelte`            | uses the page data entries                       |
| `src/routes/projekte/**`, `kunden/+page.svelte` | spent hours from the aggregate                   |
| `src/routes/+layout.svelte` / page loads        | `spentByProject` in AppData                      |

## 3. Interfaces and data

```
AppData.entries          // layout window only (90 days)
AppData.spentByProject   // Record<projectId, seconds>, all time, organisation
reports data.entries     // the page's range
```

Breaking: UI that assumed `data.entries === all history` must use the
aggregate or a page load.

## 4. Decisions

### E1 — 90-day layout window

**Chosen:** a fixed 90 days for the layout.
**Alternative:** load everything + only add indexes.
**Reason:** the growing payload is the real problem; dashboard and week view
do not need years.

### E2 — Budget via aggregate

**Chosen:** one `GROUP BY project_id` query per layout request.
**Alternative:** a query per page.
**Reason:** one cheap aggregate query replaces loading the history.

## 5. Risks and way back

| Risk                                           | Early sign                | Way back                        |
| ---------------------------------------------- | ------------------------- | ------------------------------- |
| a page shows too little history                | missing entries in a list | widen the window or a page load |
| the index push changes the production database | push log                  | indexes are additive, harmless  |

## 6. Coverage

| Spec | Implementation         |
| ---- | ---------------------- |
| A1   | entries-query org join |
| A2   | schema indexes         |
| A3   | layout 90 days         |
| A4   | reports page.server    |
| A5   | spentByProject         |
