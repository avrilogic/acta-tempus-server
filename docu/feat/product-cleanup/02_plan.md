# Product cleanup — Plan

Status: implemented · Last updated: 2026-10-03 · Spec: [`01_spec.md`](01_spec.md)

---

## 1. Approach

Pre-launch: schema renames via `db:push --force`, code renames by search.
Rename the route folders physically and add permanent German→English
redirects in `hooks.server.ts`. A feature-flag column on `organizations`.
Update docs and CLAUDE; remove `zod`; delete `/einstellungen`.

## 2. Affected parts

| Location                                  | Change                               |
| ----------------------------------------- | ------------------------------------ |
| `schema.ts` / `types.ts` / schemas        | field renames + `screenshotsEnabled` |
| `src/routes/{zeiterfassung→time,…}`       | folder renames                       |
| `hooks.server.ts`                         | 301 map for old paths                |
| `+layout.svelte` navigation               | new hrefs + flag                     |
| `src/routes/einstellungen/`               | delete                               |
| `package.json`                            | remove zod                           |
| `CLAUDE.md`, `docu/*`, `refactor-plan.md` | status/paths                         |

## 3. Interfaces and data

```
projects.budget_hours, projects.description
customers.short_name
time_entries.description
organizations.screenshots_enabled (integer bool, default 0)
```

API JSON fields: `description`, `budgetHours`, `shortName` (remote functions/forms).

## 4. Decisions

### E1 — Redirect instead of soft link

**Chosen:** physical English routes + 301 from German.
**Alternative:** keep aliases only.
**Reason:** one canonical URL; bookmarks migrate.

### E2 — Flag off by default

**Chosen:** `screenshotsEnabled` defaults to false.
**Alternative:** an env-only flag.
**Reason:** controllable per organisation; the mass-market default has no
surveillance character.

### E3 — Pre-launch push

**Chosen:** `db:push --force`, no migration files.
**Alternative:** Drizzle migrate.
**Reason:** the repository was pre-launch according to the refactoring plan;
migrations came later as their own feature.

## 5. Risks and way back

| Risk                           | Early sign     | Way back                 |
| ------------------------------ | -------------- | ------------------------ |
| local database column mismatch | runtime errors | `db:push --force` + seed |
| hidden German links            | 404 in the UI  | redirect map + grep      |

## 6. Coverage

| Spec  | Implementation                       |
| ----- | ------------------------------------ |
| A1–A2 | schema + global rename               |
| A3    | delete the folder                    |
| A4    | move routes + redirects + navigation |
| A5    | npm uninstall zod                    |
| A6    | schema flag + guards                 |
| A7    | docs                                 |
