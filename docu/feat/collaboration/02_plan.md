# Organisations, invitations, files and notifications — Plan

Status: implemented, live 2026-10-04 · Last updated: 2026-10-04 · Spec: [`01_spec.md`](01_spec.md)

---

## 1. Approach

Keep the request model the app is built on, "`locals.user.orgId` is the
organisation everything happens in", and put membership underneath it:

- A `memberships` table holds every (account, organisation, role).
  `users.org_id` keeps its name and becomes the **active** organisation.
  `validateSession` joins the membership of the active organisation and
  derives `role` and `accountKind` from it, so the hundreds of existing
  `locals.user.orgId` / `can()` call sites keep their meaning.
- Queries that list _people of an organisation_ move from `users.org_id` to
  `memberships`; user-scoped reads that lacked an organisation filter
  (attendance, contracts) get one (O5).
- Invitations, join links, notifications and platform settings are new tables
  with one server module each; the UI gets a user menu with an organisation
  switcher, a notification bell, a settings layout per area and reusable file
  components.

## 2. Affected parts

| Location                                                                       | Change                                                                                                                                                                                                                              |
| ------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `schema.ts`, `drizzle/0004_*`                                                  | `memberships`, `org_invites`, `notifications`, `platform_settings`; `organizations.uploads_enabled`; `users.notification_prefs`; `documents.project_id`, `entry_id` nullable; `users.org_id` → `on delete set null`; data migration |
| `lib/server/auth.ts`                                                           | `loadAuthUser()` joins the active membership; used by `validateSession` and login                                                                                                                                                   |
| `lib/server/memberships.ts` (new)                                              | list, add, remove, set role (last-admin guard), switch active organisation (timer/attendance guard), member queries                                                                                                                 |
| `lib/server/platform-settings.ts` (new)                                        | typed settings with defaults and a short cache; effective upload policy per organisation                                                                                                                                            |
| `lib/server/invites.ts` (new)                                                  | create, look up by token, accept (row lock), decline, revoke                                                                                                                                                                        |
| `lib/server/notifications.ts`, `lib/server/reminders.ts` (new)                 | `notify()`, preferences, budget check, reminder job                                                                                                                                                                                 |
| `lib/server/trpc/routers/account.ts`, `notifications.ts`, `invites.ts` (new)   | switch / leave organisation; notification list and read state; invitation answers                                                                                                                                                   |
| `lib/server/events.ts`                                                         | event types `notification`, `org`                                                                                                                                                                                                   |
| `routes/+layout.server.ts`                                                     | memberships, unread count, upload policy; people = members ∪ former members with bookings                                                                                                                                           |
| `routes/+layout.svelte`                                                        | user menu (dropdown: account, organisations, sign out), bell, nav sections per area                                                                                                                                                 |
| `routes/join/[token]`, `routes/no-organization` (new)                          | join flow; page for accounts without organisation                                                                                                                                                                                   |
| `routes/register`, `routes/login`                                              | invite token, invitation-only mode, safe `redirectTo`                                                                                                                                                                               |
| `routes/settings/*`                                                            | shared layout with tabs; members page: invitations, join links, remove instead of delete                                                                                                                                            |
| `routes/profile/*`                                                             | shared layout with tabs; `notifications`, `organizations` sub-pages                                                                                                                                                                 |
| `routes/admin/*`                                                               | `settings` page; organisations/users via memberships; per-organisation upload override                                                                                                                                              |
| `routes/api/documents/*`, `lib/server/files.ts`                                | project documents, visibility rules, upload policy, safe download headers, rename                                                                                                                                                   |
| `routes/documents`, `routes/projects/[id]`, `SaveEntryModal`, `DocumentsPanel` | new file components; attachments in the entry dialog; project documents                                                                                                                                                             |
| `routes/notifications` (new)                                                   | full notification list                                                                                                                                                                                                              |
| several pages                                                                  | shadcn Checkbox/Switch, ProjectCombobox, Input instead of native elements                                                                                                                                                           |
| `Dockerfile`                                                                   | `BODY_SIZE_LIMIT` (adapter-node refuses bodies over 512 KB by default)                                                                                                                                                              |
| docs, e2e                                                                      | `database.md`, `auth-roles.md`, `routes.md`, `docker.md`, `CLAUDE.md`; new specs                                                                                                                                                    |

## 3. Interfaces and data

```
memberships       (user_id, org_id) pk, role text  -- orgadmin|member|solo
users.org_id      active organisation, null = none (set null on org delete)
users.role, users.account_kind   legacy, no longer read (drop later)
users.notification_prefs jsonb   { disabled: string[], timerHours: number }

org_invites       id, org_id, token unique, email null = join link, role,
                  created_by, created_at, expires_at, max_uses, use_count,
                  revoked_at, declined_at, label
notifications     id, user_id, org_id, type, data jsonb, link, dedupe_key,
                  read_at, created_at; unique (user_id, dedupe_key)
platform_settings key pk, value jsonb, updated_at
organizations.uploads_enabled boolean null  -- null = platform default
documents.project_id not null-able FK, entry_id nullable,
                  check (entry_id is not null or project_id is not null)

tRPC  account.switchOrg { orgId }       account.leaveOrg { orgId }
      notifications.list { unreadOnly?, cursor? }  .unreadCount  .markRead { ids }
      .markAllRead  .delete { id }  .preferences / .setPreferences
      invites.respond { id, accept }
HTTP  GET/POST /join/[token]   POST /api/documents (entryId | projectId)
```

Breaking: `users.role` is no longer the source of the organisation role —
code must read `locals.user.role` (session) or `memberships.role`.

## 4. Decisions

### E1 — Active organisation per account, stored in `users.org_id`

**Chosen:** the active organisation is a column of the account.
**Alternative:** per session (cookie or `sessions.active_org_id`).
**Reason:** the stopwatch and attendance are already per account and synced
across devices; a per-session organisation would let the phone and the desktop
disagree about which organisation a running timer belongs to. Tabs of one
browser share the session anyway, so per-session would not isolate tabs either.
After a switch, an `org` event reloads the account's other tabs.

### E2 — Role derived from the membership at request time

**Chosen:** `validateSession` joins `memberships` on (user, active org) and
sets `role`, `accountKind` (`personal` org → `solo`) and `orgId` (null when the
membership is missing).
**Alternative:** keep `users.role` as a denormalised copy and update it on every
switch and role change.
**Reason:** one source of truth; a removed membership takes effect on the next
request without extra writes. One more join on an indexed primary key.

### E3 — Switching is refused while a timer runs or the account is clocked in

**Reason:** the timer row and the open attendance record carry their
organisation; stopping them from another organisation would book time into the
wrong one or fail the project check. Asking the person to stop first is clear
and keeps every existing per-account rule intact.

### E4 — Removing a member removes the membership, not the account

**Reason:** the account may belong to other organisations, and its bookings
stay in the reports (they were the reason accounts with bookings could not be
deleted). The layout's people list therefore includes former members who have
bookings in the organisation, marked as such. Deleting an organisation still
deletes accounts that belonged only to it and have no other bookings — the
previous cascade behaviour.

### E5 — Platform settings as key/value rows with typed defaults

**Chosen:** `platform_settings(key, value jsonb)` read through one module with
defaults, cached for 10 s per process and dropped on write.
**Defaults:** uploads on, 10 MB per file, quota 1024 MB per organisation,
registration open — today's behaviour, so the deploy changes nothing until a
platform admin decides otherwise.
**Reason:** new settings need no migration; a single row per setting keeps
writes conflict-free. A 10 s staleness on other pods is acceptable for these
switches.

### E6 — One invitation table for e-mail invitations and join links

E-mail invitation = `email` set, `max_uses = 1`, 14 days expiry. Join link =
`email` null, optional expiry and limit. The token is a random 24-byte
base64url string, stored as is so admins can copy a link again (it grants
membership in one organisation, nothing beyond what the admin could do by
adding the person). Acceptance locks the invitation row (`for update`) and
inserts the membership with `on conflict do nothing` (I6).

### E7 — Notifications: rows plus a live hint, texts rendered on the client

`notify()` inserts rows (`on conflict (user_id, dedupe_key) do nothing`) and
publishes a `notification` event for every row actually inserted. The
`data` column holds parameters; the client renders title and body with
`i18n.t('notify.<type>.title', data)`, so a German and an English reader see
their own language (N6). Desktop notifications use the Notification API when
the event arrives in a hidden tab (no service worker, spec non-goal).

### E8 — Reminder job on every pod, idempotent through dedupe keys

Every pod runs the reminder job every 5 minutes (first run after a random
delay). Duplicate occasions collapse on the unique `(user_id, dedupe_key)`:
`timer:<startedAt>`, `attendance:<recordId>`, `missing:<date>`,
`budget:<projectId>:<80|100>`. No leader election needed (N5). The job also
deletes notifications older than 90 days.

### E9 — Documents belong to a project, optionally to an entry

`project_id` is always set (for entry documents it follows the entry and is
updated when the entry moves to another project); `entry_id` is set for entry
attachments. Visibility (D4): org admins (`entries:read:all`) all; others
project documents (no entry) and documents on their own entries.

### E10 — Downloads: attachment by default, inline only for safe types

Inline only for raster images, PDF and plain text (served as
`text/plain; charset=utf-8`); everything else `attachment`. Always
`X-Content-Type-Options: nosniff` and `Content-Security-Policy: sandbox;
default-src 'none'; img-src 'self'; style-src 'unsafe-inline'` (D5). Markdown
is rendered in the app through DOMPurify as before.

### E11 — Upload size: platform limit plus `BODY_SIZE_LIMIT`

adapter-node refuses request bodies over 512 KB unless `BODY_SIZE_LIMIT` is
set — production uploads above that failed silently so far. The image sets
`BODY_SIZE_LIMIT=110M`; the platform setting caps file size at 100 MB.

### E12 — Settings areas as SvelteKit layouts with tab navigation

`/profile/+layout.svelte`, `/settings/+layout.svelte`, `/admin/+layout.svelte`
render a shared `SettingsNav` (tabs on wide screens, a scrollable row on
phones). The sidebar keeps work and management items; "Organisation" and
"Platform" sections each have one entry; the account area moves into the user
menu.

## 5. Risks

| Risk                                                            | Likelihood | Mitigation                                                                  |
| --------------------------------------------------------------- | ---------- | --------------------------------------------------------------------------- |
| A query still reads `users.org_id` / `users.role` as membership | medium     | grep audit in U2; e2e for O5; `role` column no longer written               |
| Cross-organisation leak through user-only filters               | medium     | attendance/contracts filtered by org; e2e switch test checks layout and API |
| Migration on live data                                          | low        | additive; memberships copied from existing columns; verified on a copy first |
| Reminder noise                                                  | medium     | per-kind opt-out, conservative defaults, dedupe per occasion                |

## 6. Rollback

Migration 0004 is additive except `documents.entry_id` becoming nullable and the
`users.org_id` foreign-key rule. Rolling back the image to the previous
version keeps working for accounts that existed before: it reads
`users.org_id` and `users.role`, which stay filled. Role changes, new
memberships and project documents made after the deploy are invisible to the
old image (it reads the legacy columns and expects `entry_id`).
