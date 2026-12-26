# Multiple roles per account — Spec

Status: implemented · Last updated: 2026-10-04

What must hold, not how it is built.

---

## 1. Problem

Every account has exactly one role: `superadmin`, `orgadmin`, `member` or
`solo`. The platform administrator therefore cannot work in an organisation:

- A superadmin has no organisation abilities. `/` redirects to `/admin`, the
  layout hides time tracking, the attendance clock and the top bar.
- The owner of the live instance needed **two accounts** on 2026-10-04:
  `one@example.com` (org admin of their organisation, tracks time) and
  `admin@example.com` (superadmin, can create organisations). Promoting the
  first account to superadmin would have removed its time tracking and
  personal workspace.

## 2. Goal

One account can hold the platform-admin role and an organisation role at the
same time, and gets the abilities of both with a single login.

### Non-goals

- Membership in several organisations (one organisation per account stays).
- Custom roles or per-organisation permission overrides.
- An invite or self-service flow for roles.

## 3. Requirements

| ID  | Requirement                                                                                                                                                | Why                                                     |
| --- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------- |
| A1  | An account can be platform admin **and** org admin or member of its organisation at the same time; its abilities are the union of both.                    | one account for the owner                               |
| A2  | Such an account tracks time, manages its organisation and reaches `/admin` with one login; the navigation shows the app and the admin area.                | no switching accounts                                   |
| A3  | A platform admin without an organisation behaves as before: lands on `/admin`, sees only the admin area.                                                   | pure operator accounts keep working                     |
| A4  | Only platform admins grant or revoke the platform-admin role; the last platform admin cannot lose it.                                                      | no lock-out, no self-service escalation                 |
| A5  | An org admin who is not a platform admin cannot reset the password of, change the role of, or delete an account that is a platform admin.                  | otherwise an org admin could take over a platform admin |
| A6  | An account without an organisation has no organisation abilities: it cannot create entries or read organisation data, whatever its organisation role says. | the union must not open org data to org-less accounts   |
| A7  | After the migration, every former `superadmin` is platform admin with unchanged access, every other account keeps its role.                                | no surprise for existing installations                  |
| A8  | The UI shows all roles of an account (admin user list, profile).                                                                                           | the state is visible                                    |

## 4. Acceptance

| ID  | Check                                                                                          | Expected                                                                                          |
| --- | ---------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| A1  | platform admin grants the role to the org admin Nora; Nora calls an admin and an org procedure | both succeed                                                                                      |
| A2  | Nora logs in                                                                                   | lands on the dashboard; navigation has "Plattform" items; `/admin` loads; creating an entry works |
| A3  | `superadmin@example.com` (no organisation) logs in                                             | lands on `/admin`; no time-tracking navigation                                                    |
| A4  | a member posts the grant action; the only platform admin revokes their own role                | 403; refused with a message                                                                       |
| A5  | an org admin resets the password of a platform admin in the same organisation                  | refused, the password still works                                                                 |
| A6  | a platform admin without an organisation calls `entries.create` for some project               | 403                                                                                               |
| A7  | migration on a database with a `superadmin` row                                                | `is_superadmin = true`, still reaches `/admin`                                                    |
| A8  | admin user list and profile of Nora after the grant                                            | show "Superadmin" and "Org-Admin"                                                                 |

## 5. Open questions

| Question                                                      | Effect                          | Status             |
| ------------------------------------------------------------- | ------------------------------- | ------------------ |
| Should the separate `admin@example.com` account be removed? | owner's decision after A1 works | open, not blocking |
