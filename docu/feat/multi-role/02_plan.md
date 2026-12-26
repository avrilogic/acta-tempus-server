# Multiple roles per account — Plan

Status: implemented · Last updated: 2026-10-04 · Spec: [`01_spec.md`](01_spec.md)

---

## 1. Approach

Split the two things one `role` column mixed: the **platform role** becomes a
flag `users.is_superadmin`, the **organisation role** stays in `users.role`
(`orgadmin | member | solo`). `can()` returns the union of both ability sets,
and organisation abilities only exist with an organisation. The layout and
redirects distinguish "platform admin without organisation" (admin-only UI, as
before) from "platform admin with organisation" (full app plus admin area).

## 2. Affected parts

| Location                                                         | Change                                                                                                   |
| ---------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- |
| `src/lib/server/db/schema.ts`, `drizzle/0003_*`                  | `is_superadmin boolean not null default false`; data migration                                           |
| `src/lib/permissions.ts`                                         | `Role` without `superadmin`; `can()` = org abilities (with org) ∪ platform abilities; `isPlatformOnly()` |
| `src/app.d.ts`, `src/lib/types.ts`                               | `isSuperadmin` on the user types                                                                         |
| `src/lib/server/auth.ts`, `user-select.ts`                       | carry `isSuperadmin` into `locals.user` and public user rows                                             |
| `src/routes/login/+page.server.ts`, `src/routes/+page.server.ts` | `/admin` only for platform-only accounts                                                                 |
| `src/routes/+layout.svelte`                                      | admin-only mode for platform-only accounts; "Plattform" nav section otherwise                            |
| `src/routes/admin/users/*`                                       | role badges; superadmin checkbox on create; `setSuperadmin` action                                       |
| `src/routes/settings/users/+page.server.ts`                      | refuse acting on platform admins unless the actor is one (A5)                                            |
| `src/lib/server/trpc/routers/entries.ts`                         | `assertProjectInOrg` requires an organisation (defence in depth, A6)                                     |
| `src/routes/profile/*`                                           | show all roles                                                                                           |
| `src/lib/server/db/seed.ts`                                      | seed superadmin via the flag                                                                             |
| `e2e/roles.spec.ts`                                              | acceptance A1–A6, A8                                                                                     |
| docs                                                             | `auth-roles.md`, `database.md`, `CLAUDE.md`                                                              |

## 3. Interfaces and data

```
users.role          text not null      -- 'orgadmin' | 'member' | 'solo'
users.is_superadmin boolean not null default false

locals.user.isSuperadmin: boolean
can(user, ability)  -- user: { role, accountKind?, orgId?, isSuperadmin? }
POST /admin/users?/setSuperadmin  { id, value: 'on' | '' }
```

Breaking: the role value `superadmin` disappears; code comparing
`role === 'superadmin'` must use `isSuperadmin` (or `can('admin:access')`).

## 4. Decisions

### E1 — Platform flag next to the organisation role

**Chosen:** `is_superadmin` boolean plus the existing single `role`.
**Alternative:** a role array (`roles text[]`, e.g. `{superadmin, orgadmin}`).
**Reason:** the two roles have different scopes (platform vs. organisation),
and `orgadmin` already contains every `member` ability — an array would allow
meaningless or contradictory combinations (`member + orgadmin`,
`solo + orgadmin`) that every check would have to reject. The UI still shows
the account's roles as a list (A8).

### E2 — Organisation abilities need an organisation

**Chosen:** `can()` grants organisation abilities only when `orgId` is not
`null`; platform abilities come from the flag.
**Alternative:** keep the stored role meaningful on its own.
**Reason:** a platform-only admin keeps `role = 'member'` (the column is not
nullable). Without this rule the union would give them `entries:create`, and
`assertProjectInOrg` skipped its check for accounts without an organisation —
a write path into every organisation (A6). Both are closed.

### E3 — Migrating existing superadmins

**Chosen:** one migration adds the column and sets
`is_superadmin = true, role = 'member'` where `role = 'superadmin'`.
**Alternative:** keep `superadmin` as a role value and add org roles on top.
**Reason:** one meaning per column. During a rolling update an old pod would
see a former superadmin as a member without organisation for a few seconds —
acceptable, there is a single such account on the live instance.

### E4 — Granting and revoking

**Chosen:** only on `/admin/users` (platform admins, `WRITE_GUARDS`), the last
platform admin cannot be revoked; creating a user can set the flag directly.
**Alternative:** let org admins grant it within their organisation.
**Reason:** the platform role spans all organisations.

### E5 — Protecting platform admins from org admins

**Chosen:** `/settings/users` actions refuse targets with `is_superadmin`
unless the actor is a platform admin too.
**Alternative:** rely on trust within the organisation.
**Reason:** a password reset by an org admin would hand over platform access (A5).

## 5. Risks and way back

| Risk                                                      | Early sign                      | Way back                                                     |
| --------------------------------------------------------- | ------------------------------- | ------------------------------------------------------------ |
| a check still compares `role === 'superadmin'`            | platform admin loses `/admin`   | `grep superadmin`; e2e A3                                    |
| platform-only admin gains org abilities through the union | e2e A6 fails                    | `can()` org guard                                            |
| migration on a database with a superadmin that has an org | role becomes member in that org | intended; promote to orgadmin in `/admin/organizations/[id]` |

## 6. Coverage

| Spec | Implementation                                  |
| ---- | ----------------------------------------------- |
| A1   | E1, E2 — `can()` union                          |
| A2   | layout "Plattform" section, login/`/` redirects |
| A3   | `isPlatformOnly()` in layout and redirects      |
| A4   | E4 — `setSuperadmin` action                     |
| A5   | E5 — settings/users guard                       |
| A6   | E2 — `can()` org guard + `assertProjectInOrg`   |
| A7   | E3 — migration 0003                             |
| A8   | role badges in admin users and profile          |
