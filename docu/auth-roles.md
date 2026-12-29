# Auth & roles

The backend decides who may do what. The web app asks the same questions with
`webui/src/lib/permissions.ts`, but only to show or hide things.

## Sessions

Sessions are rows in PostgreSQL, no JWT.

1. `SessionService/SignIn` checks the password (argon2id), opens a session and
   sets the cookie.
2. With every call `backend/crates/server/src/access.rs` looks up the cookie's
   session together with the account and its active organisation (one query), and
   hands them to the call as `Actor` and `Session`
   (`backend/crates/platform/src/session.rs`).
3. `SessionService/SignOut` deletes the session and the cookie.

| Cookie     | `session_token`                                                           |
| ---------- | ------------------------------------------------------------------------- |
| `HttpOnly` | yes, scripts cannot read it                                               |
| `Secure`   | follows the scheme of `ORIGIN` (https → on); `COOKIE_SECURE` overrides it |
| `SameSite` | `Lax`                                                                     |
| Expiry     | 30 days; a call with fewer than 15 days left moves it to 30 again         |

The token is 256 random bits, and only the cookie holds it: `sessions.id` is its
SHA-256, so the database or a backup of it opens no session. Never compare the
cookie with the stored value: the hash would then work as a token.

### When sessions end

| What                                               | Which sessions of the person end |
| -------------------------------------------------- | -------------------------------- |
| Signing out                                        | this one                         |
| Changing the own password (`/profile`)             | all others                       |
| An org admin sets the password (`/settings/users`) | all (own account: all others)    |
| A code from a mail sets it (`/forgot-password`)    | all                              |
| A platform admin locks the account                 | all                              |
| The account is deleted                             | all (foreign key)                |
| It expires                                         | this one                         |

The first six publish the live event `session`: open streams check their own
session and end when it is gone, and the page goes to `/login`. Timers and entries
hang on the account and stay untouched. Removing a membership leaves the account
signed in, without access to that organisation.

A password is set only through `set_password` in
`backend/crates/accounts/src/auth.rs`, which ends the sessions in the same
transaction. It has at least 8 characters.

### Codes by mail

Where the installation has a mail server, `backend/crates/accounts/src/mail_codes.rs`
sends eight digits that confirm the address of a sign-up, allow a new password, or show
that news may go to the address of the account ([mail.md](mail.md#who-gets-what)). A
code is valid for 30 minutes and five tries, and only its hash is stored. An address
gets at most ten a day. Asking for a new password answers the same whether the address
has an account or not.

A new password, a provider that is connected or disconnected and a new access of a program
are told to the owner of the account (`tell_owner` in `platform/src/notifications.rs`), by
mail as well once the address is confirmed.

### Providers

People can also come through an OpenID Connect provider ([providers.md](providers.md)):
that of the installation opens the account, that of an organisation only this
organisation. `accounts/src/providers.rs` keeps the settings, `accounts/src/arrivals.rs`
goes the way there and back, the protocol is in `idp-kit`.

- A session of an organisation's provider has `sessions.scope_org_id`; `Actor::only_org`
  says so. It cannot switch, change the password or connect anything (`Need::Account` in
  the access tables), sets no password of others and makes nobody an org admin
  (`Actor::whole`), and it lasts 12 hours or until the provider is changed.
- An organisation can require its provider. A session of the whole account then sees it only
  after a visit there (`session_proofs`, 12 hours). Until then `Actor::org_id` is empty and
  `Actor::closed_org` names it, so every call that needs an organisation refuses.
- A person is issuer and subject (`identities`), never the e-mail address. Connecting an
  existing account needs its password.

### Too many attempts

Five wrong passwords for an address lock the sign-in with that address for 15
minutes. An address nobody has takes as long to refuse as a wrong password. The
counter is in the database (`rate_counters`) and holds for all replicas. Signing
up with an address that is taken counts too.

### Locked accounts

Platform admins lock and unlock accounts on `/admin/users`
(`backend/crates/accounts/src/account_lock.rs`,
[specs/017](../specs/017-lock-accounts/spec.md)). While an account is locked:

- it has no session and gets none, also when someone signs in at the same moment;
- its API keys answer 401; they are not revoked and work again after unlocking;
- the sign-in page says that it is locked, but only after the right password.

Nothing is deleted or stopped: entries, memberships, keys, a running timer and an
open clock-in stay. The dialog says so when one of the two is running. Nobody
locks their own account, and a locked platform admin does not count when the app
checks that one of them stays.

## Organisations and memberships

An account belongs to any number of organisations (`memberships`). One of them is
**active** (`users.org_id`): everything the account sees and writes belongs to it,
and `Actor` describes the role there. The user menu switches it
(`AccountService/SwitchOrg`), refused while a timer runs or the account is clocked
in ([feat/collaboration](feat/collaboration/02_plan.md)).

| Kind of organisation | Created by                                | What it is                                               |
| -------------------- | ----------------------------------------- | -------------------------------------------------------- |
| `personal`           | signing up on `/register`                 | the workspace of one person, role `solo`                 |
| `team`               | a platform admin (`/admin/organizations`) | an organisation with members, roles `member`, `orgadmin` |

Whoever joins a team keeps the personal workspace and switches between the two.
An account that signed up through an invitation gets no personal workspace.

- **Joining:** org admins invite by e-mail (one use, bound to the address, 14
  days) or make join links (optional end and number of uses) on
  `/settings/users`. `/register` is open to everyone or to invitations only,
  depending on the platform's settings.
- **Leaving:** `/profile/organizations`. Removing a member ends the membership
  only; the account and its bookings stay. The last org admin can neither leave
  nor lose the role.
- **Without an organisation** an account sees `/no-organization`, its profile and
  its notifications.

The first platform admin of a new installation is made with one SQL statement
([deploy/docker.md](deploy/docker.md#5-create-the-first-accounts)).

## Roles

An account has one role per organisation (`memberships.role`) and can also be a
platform admin (`users.is_superadmin`). It may do the union of both
([feat/multi-role](feat/multi-role/01_spec.md)). Without an active organisation it
has none of the abilities of an organisation.

- `member`: works with their own data.
- `orgadmin`: everything a member may, and manages the organisation.
- `solo`: one person who manages everything alone; no team, no members, no
  cost-control export.
- **Platform admin:** `admin:access`, `admin:orgs:manage`, `admin:users:manage`.
  With an organisation they see the app plus the section "Plattform"; without one
  only `/admin`.

| Ability                                                      | `member` | `orgadmin` | `solo` |
| ------------------------------------------------------------ | :------: | :--------: | :----: |
| `entries:read:own`, `:create`, `:edit:own`, `:delete:own`    |    ✓     |     ✓      |   ✓    |
| `projects:read`, `customers:read`                            |    ✓     |     ✓      |   ✓    |
| `attendance:read:own`, `attendance:manage:own`               |    ✓     |     ✓      |   ✓    |
| `absences:read:own`, `absences:manage:own`                   |    ✓     |     ✓      |   ✓    |
| `users:read`                                                 |    ✓     |     ✓      |        |
| `projects:manage`, `customers:manage`, `activities:manage`   |          |     ✓      |   ✓    |
| `settings:read`, `settings:manage`                           |          |     ✓      |   ✓    |
| `holidays:manage`                                            |          |     ✓      |   ✓    |
| `leave:manage:own`                                           |          |            |   ✓    |
| `entries:read:all`, `entries:edit:any`, `entries:delete:any` |          |     ✓      |        |
| `attendance:read:all`, `attendance:manage:all`               |          |     ✓      |        |
| `absences:read:all`, `absences:manage:all`                   |          |     ✓      |        |
| `leave:approve`, `leave:manage:all`                          |          |     ✓      |        |
| `users:manage`                                               |          |     ✓      |        |
| `export:kostenkontrolle`                                     |          |     ✓      |        |

The backend's list is `backend/crates/rules/src/permissions.rs`, with the same
names in Rust's spelling (`Ability::EntriesReadAll`). Whoever changes one of the
two lists changes the other.

**Platform admins are protected.** Only platform admins grant the role
(`/admin/users`), and the last one can neither lose it nor be deleted. An org admin
who is no platform admin cannot reset the password of a platform admin in the
organisation, change their role or remove them. Nor can an org admin reset the
password of an account that also belongs elsewhere: that would open the other
organisation to them (`changeable_member` and `reset_password` in
`backend/crates/accounts/src/people.rs`).

## Checking access

**The call.** Every area has a table `ACCESS` that names each of its calls and
what it needs:

```rust
pub const ACCESS: &Access = &[
    ("acta.entries.v1.EntriesService/Create", Need::SignedIn),
    ("acta.entries.v1.ProjectsService/Create", Need::Can(ProjectsManage)),
    ("acta.signup.v1.SignUpService/Status", Need::Public),
];
```

The server refuses a call without a line, and a test compares the tables with the
contract. The tables are in `rpc.rs` or `rpc/mod.rs` of the area's crate.

**The row.** What depends on the data is checked where the data is read: the row
belongs to the active organisation, and it is the person's own or they may touch
those of others.

```rust
let org_id = me.org()?;                          // refused without an organisation
me.require(Ability::AttendanceManageAll)?;       // refused without the ability
if row.user_id != me.id && !me.can(Ability::EntriesEditAny) { … }
```

**The page.** `webui/src/routes/(app)/+layout.ts` sends visitors to
`/login?redirectTo=<path>` and back after signing in (only to paths of the app,
`webui/src/lib/safe-redirect.ts`). The layouts of `/admin` and `/settings` show
an error without `admin:access` or `settings:read`. In components:

```svelte
{#if can(data.currentUser, 'projects:manage')}…{/if}
```

**Other origins.** A writing request to the API or the file addresses with an
`Origin` header must come from the app: from `ORIGIN`, one of `TRUSTED_ORIGINS`,
or, when `ORIGIN` is not set, the host that was called. Otherwise it answers 403
`Cross-site request forbidden`.

**Agents** come in through `/mcp` with an API key instead of the cookie; what a
key may do is in [agent-bridge.md](agent-bridge.md).

## First setup

An account with the role `solo` or `orgadmin` is sent to `/onboarding` until
`users.onboarding_completed_at` is set: activities, customer, project, working
time, done. "Später einrichten" sets it as well, so the wizard does not come
again. Members and platform admins without an organisation never see it. New
organisations already have a few activities.
