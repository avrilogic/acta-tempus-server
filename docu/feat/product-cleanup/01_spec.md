# Product cleanup — Spec

Status: implemented · Last updated: 2026-10-03

What must hold, not how it is built.

---

## 1. Problem

After phase 1 (tasks removed), inconsistencies from the refactoring plan
remain: abbreviated fields (`comment`, `budgetH`, `desc`, `short`), the dead
route `/einstellungen`, a German/English route mix, the unused dependency
`zod`, niche features (screenshots) that cannot be switched off, outdated
CLAUDE/architecture notes.

## 2. Goal

Field names are spelled out and consistent; URL paths are English; dead code
and unused dependencies are gone; screenshots are off by default via an
organisation feature flag; the docs match the code.

### Non-goals

- Removing the attendance clock or the holiday cron
- Invite / password reset
- Switching UI texts to English (they stay German)
- A full shadcn UI cleanup

## 3. Requirements

| ID  | Requirement                                                                                                                                                         | Why                     |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------- |
| A1  | `timeEntries.comment` is called `description` in the domain/API; database column `description`.                                                                     | one language            |
| A2  | `projects.budgetH` → `budgetHours`, `projects.desc` → `description`; `customers.short` → `shortName`.                                                               | no abbreviations        |
| A3  | The route `/einstellungen` no longer exists.                                                                                                                        | dead code               |
| A4  | Public app routes are English: `/time`, `/projects`, `/customers`, `/reports`, `/attendance`, `/calendar`, `/documents`, `/profile` (old German URLs redirect 301). | CLAUDE convention       |
| A5  | The dependency `zod` is removed if unused.                                                                                                                          | ballast                 |
| A6  | Organisations have the feature flag `screenshotsEnabled` (default `false`); screenshot navigation/API only when on.                                                 | isolate a niche feature |
| A7  | CLAUDE.md and `docu/` name the remote functions, the correct routes and the existing e2e tests.                                                                     | docs = reality          |

## 4. Acceptance

| ID    | Check                                            | Expected                                        |
| ----- | ------------------------------------------------ | ----------------------------------------------- |
| A1–A2 | schema + types + UI forms                        | new names, app starts, saving an entry works    |
| A3    | `curl -I /einstellungen`                         | 404                                             |
| A4    | old URL `/zeiterfassung`                         | 301 → `/time`; new pages load                   |
| A5    | `package.json` without `zod`; `npm ls zod` empty | ok                                              |
| A6    | new organisation / default                       | screenshot navigation off; API 403/404 when off |
| A7    | CLAUDE.md / docu/routes.md                       | English paths, remote functions mentioned       |

## 5. Open questions

| Question | Effect | Status        |
| -------- | ------ | ------------- |
| —        | —      | none blocking |
