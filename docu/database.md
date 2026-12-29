# Database schema

PostgreSQL or SQLite, read and written with plain SQL through one port
([architecture.md](architecture.md#the-database)). The schema is described by
the migrations in `backend/crates/platform/migrations/` (`NNNN_name.sql`) and by
this file; there is no schema file in the code. Whoever adds a migration updates
this file with it.

**SQLite** has the same tables from `migrations-sqlite/`, which began with the state of
`0015`. The types below are PostgreSQL's; there `bigint` and `timestamptz` are
`integer` (epoch milliseconds), `jsonb` is `text`. Every change comes twice, a file in
each directory; a test compares tables, columns and foreign keys
(`platform/src/db/mod.rs`).

`acta-tempus move-to` copies an SQLite file into an empty PostgreSQL database
(`platform/src/db/transfer.rs`, [specs/022](../specs/022-move-to-postgres/plan.md)). It takes
the tables and their order from the file and the types from PostgreSQL. A new table comes
along by itself; its test wants a row of it in `transfer/rows.sql`, and a type that no
column had before needs a line in `Shape`.

## Migrations

`acta-tempus migrate` applies what is missing, one replica at a time (advisory
lock `acta:migrate`), and notes it in `_sqlx_migrations`. With
`MIGRATE_ON_START=1` the program does the same before it serves. How to add one:
[development.md](development.md#change-the-schema).

- A file that is in `main` never changes again: sqlx compares its checksum.
- A migration works with the code of the previous release, because old and new
  replicas run side by side during an update (expand, then contract).
- A migration this program does not know is no error, so the previous release
  can be started again. On SQLite it is one: before it changes the tables the
  program copies the file instead (`server/src/backup.rs`).
- A database of release 0.3 or older is taken over by itself: what its list of
  applied migrations (schema `drizzle`) names counts as applied
  (`backend/crates/platform/src/db/postgres.rs`).

## Conventions

| What            | How                                                                                                 |
| --------------- | --------------------------------------------------------------------------------------------------- |
| Instants        | `bigint`, epoch milliseconds (an `integer` would overflow)                                          |
| Calendar days   | `timestamptz` holding local midnight in the zone of `TZ`; text `YYYY-MM-DD` where the table says so |
| Durations       | seconds (`duration_sec`)                                                                            |
| Decimals, flags | `double precision`, `boolean`                                                                       |
| IDs             | text, prefix and UUID: `new_id("att")` (`backend/crates/platform/src/ids.rs`)                       |
| Order           | every list query has an `order by`; PostgreSQL keeps no insertion order                             |

**Time zone.** All replicas run with the same `TZ`, the one the existing data was
written with; otherwise a day is no longer found under its midnight.
`time_entries.date` is the exception: it is the instant of the start, not
midnight. Filter the entries of a day with a range, never with `date =`.

**Deletes.** The foreign keys decide. What a parent owns goes with it
(`cascade`), an optional reference is cleared (`set null`), and bookings
(`time_entries`) never cascade: the database refuses to delete a user or a project
that still has some. Use `backend/crates/accounts/src/deletion.rs`.

**One place that writes.** Time entries are written only in
`backend/crates/entries/src/entry_store.rs`, customers, projects and activities
only in `backend/crates/entries/src/master_data.rs`: both add the row of the
history (`entry_changes`, `master_data_changes`) in the same transaction. A direct
write would break the history, the undo and the change feed;
`backend/crates/server/tests/architecture.rs` refuses it.

**Constraints against races.** At most one open clock-in per user and day, one
timer per user, one row per imported holiday, one sync run per cron slot, one
answer per `request_id` of an agent. Code relies on them instead of checking
first.

## Overview

```
organizations ─┬─ memberships ── users ─┬─ sessions ── session_proofs
               │                        ├─ identities
               ├─ org_providers         ├─ notifications
               ├─ org_invites           ├─ mails
               │                        ├─ active_timers
               │                        └─ api_keys ─┬─ mcp_requests
               │                                     └─ agent_timer_ops
               ├─ activities
               ├─ customers ── projects ── time_entries ── documents
               │                  └─ documents, screenshots
               ├─ entry_changes, master_data_changes          (history)
               │
               ├─ attendance_records
               ├─ work_time_contracts
               ├─ work_models ── recording_modes, work_assignments
               │
               ├─ leaves, leave_years, leave_adjustments
               ├─ special_days, work_absences
               └─ org_holiday_regions ── holiday_regions ── imported_holidays

agent_reports ── agent_report_sends, agent_report_jobs, agent_report_updates

platform_settings · holiday_sync_config · rate_counters       (whole platform)
```

In the tables below, `PK` is the primary key; "References, on delete" names the
table a foreign key points to and what happens when that row is deleted.

## Accounts

### `organizations`

| Column                   | Type                                   | Description                                                               |
| ------------------------ | -------------------------------------- | ------------------------------------------------------------------------- |
| `id`                     | text PK                                | `org-…`                                                                   |
| `name`                   | text NOT NULL                          | display name                                                              |
| `slug`                   | text NOT NULL UNIQUE                   | URL-safe identifier                                                       |
| `weekly_hours_target`    | double precision NOT NULL DEFAULT `40` | weekly target hours, the default of the organisation                      |
| `work_days`              | text NOT NULL DEFAULT `'[1,2,3,4,5]'`  | JSON array of ISO weekdays: 1 = Monday … 7 = Sunday                       |
| `logo_path`              | text                                   | uploaded logo; its storage key follows from it                            |
| `primary_color`          | text NOT NULL DEFAULT `'#2B6CB0'`      | branding                                                                  |
| `secondary_color`        | text NOT NULL DEFAULT `'#3D5A73'`      | branding                                                                  |
| `kind`                   | text NOT NULL DEFAULT `'team'`         | `team` or `personal` (one person's own workspace)                         |
| `screenshots_enabled`    | boolean NOT NULL DEFAULT `false`       | screenshots feature flag                                                  |
| `uploads_enabled`        | boolean                                | set by platform admins only; null = the platform's default                |
| `default_locale`         | text NOT NULL DEFAULT `'de'`           | `de` or `en`                                                              |
| `leave_approval`         | boolean NOT NULL DEFAULT `true`        | teams only: leave is a request an admin decides; false = approved at once |
| `leave_carryover_until`  | text NOT NULL DEFAULT `'03-31'`        | last day carried-over leave counts, `MM-DD`; empty = no deadline          |
| `default_leave_days`     | double precision                       | leave days per year, the default of the organisation                      |
| `agent_access`           | boolean NOT NULL DEFAULT `false`       | teams only: members may create API keys for agents                        |
| `agent_write_window_max` | integer NOT NULL DEFAULT `14`          | days back an agent's key may write at most, 0–90                          |
| `created_at`             | bigint NOT NULL                        | epoch ms                                                                  |

### `users`

| Column                    | Type                             | References, on delete   | Description                                                                                        |
| ------------------------- | -------------------------------- | ----------------------- | -------------------------------------------------------------------------------------------------- |
| `id`                      | text PK                          |                         | `usr-…`                                                                                            |
| `email`                   | text NOT NULL UNIQUE             |                         | login                                                                                              |
| `username`                | text NOT NULL UNIQUE             |                         |                                                                                                    |
| `first_name`              | text NOT NULL                    |                         |                                                                                                    |
| `last_name`               | text NOT NULL                    |                         |                                                                                                    |
| `password_hash`           | text NOT NULL                    |                         | argon2id; read only where a password is checked, never sent                                        |
| `role`                    | text NOT NULL DEFAULT `'member'` |                         | legacy; the role in each organisation is in `memberships`                                          |
| `is_superadmin`           | boolean NOT NULL DEFAULT `false` |                         | platform admin, in addition to any role                                                            |
| `account_kind`            | text NOT NULL DEFAULT `'team'`   |                         | legacy; follows from the kind of the active organisation                                           |
| `org_id`                  | text                             | organizations, set null | the **active** organisation; null = none                                                           |
| `initials`                | text NOT NULL                    |                         | 2–3 letters for the avatar                                                                         |
| `color`                   | text NOT NULL                    |                         | avatar colour (hex)                                                                                |
| `job_title`               | text NOT NULL DEFAULT `''`       |                         |                                                                                                    |
| `weekly_hours_target`     | double precision                 |                         | personal target; null = the organisation's default                                                 |
| `onboarding_completed_at` | bigint                           |                         | epoch ms; null = the setup is still to come                                                        |
| `locale`                  | text                             |                         | `de` or `en`; null = cookie, browser, organisation                                                 |
| `notification_prefs`      | jsonb NOT NULL DEFAULT `'{}'`    |                         | `{ disabled: string[], timerHours: number, mail: { preset, own } }`                                |
| `email_confirmed_at`      | bigint                           |                         | epoch ms; since then the address is known to be theirs, and news may go there ([mail.md](mail.md)) |
| `disabled_at`             | bigint                           |                         | epoch ms; the account is locked since then; null = open                                            |
| `created_at`              | bigint NOT NULL                  |                         | epoch ms                                                                                           |
| `updated_at`              | bigint NOT NULL                  |                         | epoch ms                                                                                           |

Indexes: `(org_id)`.

### `memberships`

The organisations of an account with its role in each
([feat/collaboration](feat/collaboration/02_plan.md) E1, E2).

| Column       | Type            | References, on delete  | Description                    |
| ------------ | --------------- | ---------------------- | ------------------------------ |
| `user_id`    | text (PK)       | users, cascade         |                                |
| `org_id`     | text (PK)       | organizations, cascade |                                |
| `role`       | text NOT NULL   |                        | `orgadmin`, `member` or `solo` |
| `created_at` | bigint NOT NULL |                        | epoch ms                       |

Indexes: `(org_id)`.

### `former_memberships`

Who has left an organisation or was removed: its sign-in provider alone does not bring them
back ([providers.md](providers.md)). PK `(user_id, org_id)`, index `(org_id)`.

| Column     | Type            | References, on delete  | Description |
| ---------- | --------------- | ---------------------- | ----------- |
| `user_id`  | text NOT NULL   | users, cascade         |             |
| `org_id`   | text NOT NULL   | organizations, cascade |             |
| `ended_at` | bigint NOT NULL |                        | epoch ms    |

### `org_invites`

Invitations by e-mail (`email` set, `max_uses` 1) and join links (`email` null).

| Column        | Type                         | References, on delete  | Description                           |
| ------------- | ---------------------------- | ---------------------- | ------------------------------------- |
| `id`          | text PK                      |                        | `inv-…`                               |
| `org_id`      | text NOT NULL                | organizations, cascade |                                       |
| `token`       | text NOT NULL UNIQUE         |                        | the secret part of `/join/<token>`    |
| `email`       | text                         |                        | invited address; null = join link     |
| `role`        | text NOT NULL                |                        | `orgadmin` or `member`                |
| `label`       | text NOT NULL DEFAULT `''`   |                        | name of a join link                   |
| `created_by`  | text                         | users, set null        |                                       |
| `created_at`  | bigint NOT NULL              |                        | epoch ms                              |
| `expires_at`  | bigint                       |                        | null = never                          |
| `max_uses`    | integer                      |                        | null = unlimited                      |
| `use_count`   | integer NOT NULL DEFAULT `0` |                        | raised under a row lock when accepted |
| `revoked_at`  | bigint                       |                        |                                       |
| `declined_at` | bigint                       |                        | e-mail invitations                    |

Indexes: `(org_id)`, `(email)`.

### `sessions`

| Column         | Type            | References, on delete  | Description                                                                 |
| -------------- | --------------- | ---------------------- | --------------------------------------------------------------------------- |
| `id`           | text PK         |                        | SHA-256 (hex) of the token in the cookie, never the token                   |
| `user_id`      | text NOT NULL   | users, cascade         |                                                                             |
| `expires_at`   | bigint NOT NULL |                        | 30 days ahead, renewed when fewer than 15 are left                          |
| `created_at`   | bigint NOT NULL |                        | epoch ms                                                                    |
| `scope_org_id` | text            | organizations, cascade | opened by the provider of this organisation: the session opens nothing else |

### `session_proofs`

The providers a session of the whole account has been to as well, for organisations that
require theirs. PK `(session_id, org_id)`.

| Column       | Type            | References, on delete  | Description                        |
| ------------ | --------------- | ---------------------- | ---------------------------------- |
| `session_id` | text NOT NULL   | sessions, cascade      |                                    |
| `org_id`     | text NOT NULL   | organizations, cascade |                                    |
| `until`      | bigint NOT NULL |                        | epoch ms, 12 hours after the visit |

### `identities`

Who somebody is at a provider.

| Column       | Type            | References, on delete  | Description                                     |
| ------------ | --------------- | ---------------------- | ----------------------------------------------- |
| `id`         | text PK         |                        |                                                 |
| `org_id`     | text            | organizations, cascade | whose provider; empty: that of the installation |
| `issuer`     | text NOT NULL   |                        |                                                 |
| `subject`    | text NOT NULL   |                        | the provider's name for the person, for good    |
| `user_id`    | text NOT NULL   | users, cascade         |                                                 |
| `created_at` | bigint NOT NULL |                        | epoch ms                                        |

Unique: `(org_id, issuer, subject)`. Index: `(user_id)`.

### `org_providers`

The sign-in provider of an organisation ([providers.md](providers.md)).

| Column                | Type             | References, on delete  | Description                                    |
| --------------------- | ---------------- | ---------------------- | ---------------------------------------------- |
| `org_id`              | text PK          | organizations, cascade |                                                |
| `label`               | text NOT NULL    |                        | name on the button                             |
| `issuer`, `client_id` | text NOT NULL    |                        |                                                |
| `client_secret`       | text NOT NULL    |                        | sealed with `SECRET_KEY`, for this row only    |
| `tested_at`           | bigint           |                        | somebody came back from it with these settings |
| `enabled`, `required` | boolean NOT NULL |                        |                                                |
| `updated_by`          | text             | users, set null        |                                                |
| `updated_at`          | bigint NOT NULL  |                        | epoch ms                                       |

### `notifications`

| Column       | Type                            | References, on delete  | Description                                                                              |
| ------------ | ------------------------------- | ---------------------- | ---------------------------------------------------------------------------------------- |
| `id`         | text PK                         |                        | `ntf-…`                                                                                  |
| `user_id`    | text NOT NULL                   | users, cascade         | recipient                                                                                |
| `org_id`     | text                            | organizations, cascade | the organisation it concerns, if any                                                     |
| `type`       | text NOT NULL                   |                        | see `webui/src/lib/notifications.ts`                                                     |
| `data`       | jsonb NOT NULL DEFAULT `'{}'`   |                        | parameters of the text; the browser writes it in the reader's language (`notify.<type>`) |
| `link`       | text                            |                        | path to open                                                                             |
| `dedupe_key` | text                            |                        | one notification per recipient and key, e.g. `budget:<project>:<hours>:80`               |
| `read_at`    | bigint                          |                        |                                                                                          |
| `created_at` | bigint NOT NULL                 |                        | removed after 90 days                                                                    |
| `listed`     | boolean NOT NULL DEFAULT `true` |                        | `false`: they want it by mail only                                                       |
| `mail`       | text                            |                        | `atOnce`, `daily` until the mail of the day, `told` after it, or null                    |

Unique: `(user_id, dedupe_key)`. Indexes: `(user_id, created_at)`, `(created_at)` where `mail`
is `daily`.

### `mails`

What waits for the mail server ([mail.md](mail.md#how-they-go-out)); a row goes when it is
taken. The address is looked up when it goes out.

| Column       | Type                         | References, on delete | Description                        |
| ------------ | ---------------------------- | --------------------- | ---------------------------------- |
| `id`         | text PK                      |                       | `mail-…`; part of the `Message-ID` |
| `user_id`    | text NOT NULL                | users, cascade        | recipient                          |
| `letter`     | jsonb NOT NULL               |                       | subject, text, HTML                |
| `tries`      | integer NOT NULL DEFAULT `0` |                       |                                    |
| `next_at`    | bigint NOT NULL              |                       | epoch ms; due from then on         |
| `expires_at` | bigint NOT NULL              |                       | epoch ms; given up after that      |

Indexes: `(next_at)`, `(user_id)`.

### `platform_settings`

One row per setting; a missing row means the default in
`backend/crates/platform/src/platform_settings.rs`: `registration` (`open`),
`uploadsEnabled` (on), `uploadMaxMb` (10), `orgQuotaMb` (1024, 0 = unlimited),
`mcpEnabled`, `agentReportsEnabled`, `personReportsEnabled` (off). The row
`agentReports.postgateCursor` is no setting: it holds how far the feed of
postgate has been read.

| Column       | Type            | Description         |
| ------------ | --------------- | ------------------- |
| `key`        | text PK         | name of the setting |
| `value`      | jsonb NOT NULL  |                     |
| `updated_at` | bigint NOT NULL | epoch ms            |

## Master data

### `activities`

New organisations start with five
(`backend/crates/entries/src/default_activities.rs`).

| Column      | Type                              | References, on delete  | Description                                                  |
| ----------- | --------------------------------- | ---------------------- | ------------------------------------------------------------ |
| `id`        | text PK                           |                        | `act-…`                                                      |
| `org_id`    | text NOT NULL                     | organizations, cascade |                                                              |
| `name`      | text NOT NULL                     |                        | e.g. "Entwicklung", "Meeting"                                |
| `color`     | text NOT NULL DEFAULT `'#2B6CB0'` |                        | colour of the badge                                          |
| `icon`      | text                              |                        | optional icon name                                           |
| `agent_via` | text                              |                        | `mcp/<client>` when an agent changed the row last, else null |

Indexes: `(org_id)`.

### `customers`

| Column       | Type          | References, on delete  | Description         |
| ------------ | ------------- | ---------------------- | ------------------- |
| `id`         | text PK       |                        | `cust-…`            |
| `org_id`     | text NOT NULL | organizations, cascade |                     |
| `name`       | text NOT NULL |                        |                     |
| `short_name` | text NOT NULL |                        | abbreviation        |
| `city`       | text NOT NULL |                        |                     |
| `color`      | text NOT NULL |                        | avatar colour (hex) |
| `initials`   | text NOT NULL |                        |                     |
| `agent_via`  | text          |                        | as in `activities`  |

Indexes: `(org_id)`.

### `projects`

| Column         | Type                            | References, on delete  | Description                              |
| -------------- | ------------------------------- | ---------------------- | ---------------------------------------- |
| `id`           | text PK                         |                        | `p-…`                                    |
| `org_id`       | text NOT NULL                   | organizations, cascade |                                          |
| `title`        | text NOT NULL                   |                        |                                          |
| `customer_id`  | text                            | customers, set null    | null = internal                          |
| `status`       | text NOT NULL                   |                        | `active`, `paused`, `internal` or `done` |
| `budget_hours` | double precision NOT NULL       |                        | budget in hours                          |
| `billable`     | boolean NOT NULL DEFAULT `true` |                        | the default of new entries               |
| `lead`         | text                            | users, set null        | project lead                             |
| `description`  | text NOT NULL DEFAULT `''`      |                        |                                          |
| `agent_via`    | text                            |                        | as in `activities`                       |

Indexes: `(org_id)`.

### `master_data_changes`

One row for each customer, project or activity a write touched: the history, the
source of the agent marker, and what an undo restores (specs/015).

| Column      | Type            | References, on delete  | Description                                     |
| ----------- | --------------- | ---------------------- | ----------------------------------------------- |
| `seq`       | bigserial PK    |                        | order of the changes                            |
| `op_id`     | text NOT NULL   |                        | rows of one write share it                      |
| `org_id`    | text NOT NULL   | organizations, cascade |                                                 |
| `entity`    | text NOT NULL   |                        | `customer`, `project` or `activity`             |
| `row_id`    | text NOT NULL   |                        | no foreign key: a deleted row keeps its history |
| `kind`      | text NOT NULL   |                        | `created`, `updated` or `deleted`               |
| `at`        | bigint NOT NULL |                        | epoch ms                                        |
| `actor_id`  | text            | users, set null        | who                                             |
| `via`       | text NOT NULL   |                        | `app` or `mcp/<client>`                         |
| `key_id`    | text            | api_keys, set null     | the API key, if an agent wrote                  |
| `revert_of` | text            |                        | the `op_id` this write took back                |
| `before`    | jsonb           |                        | the fields before                               |
| `after`     | jsonb           |                        | the fields after                                |

Indexes: `(entity, row_id, seq)`, `(op_id)`, `(org_id, seq)`, `(key_id, at)`.

## Time entries and timer

### `time_entries`

| Column         | Type                             | References, on delete | Description                                                  |
| -------------- | -------------------------------- | --------------------- | ------------------------------------------------------------ |
| `id`           | text PK                          |                       | `e-…`                                                        |
| `user_id`      | text NOT NULL                    | users, **refuse**     | a user with bookings cannot be deleted                       |
| `project_id`   | text NOT NULL                    | projects, **refuse**  | a project with bookings cannot be deleted                    |
| `activity_id`  | text                             | activities, set null  |                                                              |
| `date`         | timestamptz NOT NULL             |                       | the instant of the start, written together with `started_at` |
| `started_at`   | bigint NOT NULL                  |                       | start, epoch ms                                              |
| `duration_sec` | integer NOT NULL                 |                       | seconds                                                      |
| `description`  | text NOT NULL DEFAULT `''`       |                       |                                                              |
| `billable`     | boolean NOT NULL DEFAULT `true`  |                       |                                                              |
| `transferred`  | boolean NOT NULL DEFAULT `false` |                       | handed over to external invoicing                            |
| `version`      | integer NOT NULL DEFAULT `0`     |                       | counts the changes; an edit of an old version is refused     |
| `agent_via`    | text                             |                       | `mcp/<client>` when an agent wrote the text last, else null  |

Indexes: `(user_id)`, `(project_id)`, `(date)`.

### `entry_changes`

One row for each time entry a write touched, whatever made it: the history, the
undo and the change feed (specs/013).

| Column      | Type            | References, on delete  | Description                                       |
| ----------- | --------------- | ---------------------- | ------------------------------------------------- |
| `seq`       | bigserial PK    |                        | per person in the order of the commits            |
| `op_id`     | text NOT NULL   |                        | rows of one write share it                        |
| `entry_id`  | text NOT NULL   |                        | no foreign key: a deleted entry keeps its history |
| `user_id`   | text NOT NULL   | users, cascade         | whose entry                                       |
| `org_id`    | text NOT NULL   | organizations, cascade |                                                   |
| `kind`      | text NOT NULL   |                        | `created`, `updated` or `deleted`                 |
| `at`        | bigint NOT NULL |                        | epoch ms                                          |
| `actor_id`  | text            | users, set null        | who wrote                                         |
| `via`       | text NOT NULL   |                        | `app`, `timer` or `mcp/<client>`                  |
| `key_id`    | text            | api_keys, set null     | the API key, if an agent wrote                    |
| `revert_of` | text            |                        | the `op_id` this write took back                  |
| `before`    | jsonb           |                        | the fields before                                 |
| `after`     | jsonb           |                        | the fields after                                  |

Indexes: `(user_id, seq)`, `(entry_id, seq)`, `(op_id)`, `(key_id, at)`.

### `active_timers`

The running or paused timer of a user, one at most, shared by all their devices.

| Column               | Type                          | References, on delete  | Description                                                                     |
| -------------------- | ----------------------------- | ---------------------- | ------------------------------------------------------------------------------- |
| `user_id`            | text PK                       | users, cascade         |                                                                                 |
| `org_id`             | text NOT NULL                 | organizations, cascade |                                                                                 |
| `project_id`         | text NOT NULL                 | projects, cascade      |                                                                                 |
| `activity_id`        | text                          | activities, set null   |                                                                                 |
| `description`        | text NOT NULL DEFAULT `''`    |                        |                                                                                 |
| `billable`           | boolean                       |                        | null = the project's default when it stops                                      |
| `state`              | text NOT NULL                 |                        | `running` or `paused`                                                           |
| `started_at`         | bigint NOT NULL               |                        | first start; becomes the start of the first entry                               |
| `segment_started_at` | bigint                        |                        | start of the running segment; null while paused                                 |
| `accumulated_ms`     | bigint NOT NULL DEFAULT `0`   |                        | time of all finished segments                                                   |
| `segments`           | jsonb NOT NULL DEFAULT `'[]'` |                        | finished segments as `[startMs, endMs]`; stopping writes one entry for each     |
| `undo`               | jsonb                         |                        | the state before the last switch, for undoing it; cleared by every other change |
| `version`            | integer NOT NULL DEFAULT `1`  |                        | every change raises it; a device with an old version gets a conflict            |
| `updated_at`         | bigint NOT NULL               |                        | epoch ms                                                                        |

### `agent_timer_ops`

What an agent did to a person's timer, so that taking the operation back restores
it.

| Column          | Type            | References, on delete  | Description                            |
| --------------- | --------------- | ---------------------- | -------------------------------------- |
| `op_id`         | text PK         |                        | the operation, also in `entry_changes` |
| `user_id`       | text NOT NULL   | users, cascade         |                                        |
| `org_id`        | text NOT NULL   | organizations, cascade |                                        |
| `key_id`        | text            | api_keys, set null     |                                        |
| `kind`          | text NOT NULL   |                        | `start`, `stop` or `switch`            |
| `previous`      | jsonb           |                        | the timer before; null for a start     |
| `after_version` | integer         |                        | the version it left; null after a stop |
| `at`            | bigint NOT NULL |                        | epoch ms                               |

Indexes: `(user_id, at)`.

## Working time

### `attendance_records`

The Stempeluhr: one row per clock-in.

| Column        | Type                             | References, on delete  | Description                                     |
| ------------- | -------------------------------- | ---------------------- | ----------------------------------------------- |
| `id`          | text PK                          |                        | `att-…`                                         |
| `user_id`     | text NOT NULL                    | users, cascade         |                                                 |
| `org_id`      | text NOT NULL                    | organizations, cascade |                                                 |
| `date`        | timestamptz NOT NULL             |                        | local midnight of the working day               |
| `type`        | text NOT NULL DEFAULT `'work'`   |                        | `work` or `business_trip`                       |
| `clocked_in`  | bigint NOT NULL                  |                        | epoch ms                                        |
| `clocked_out` | bigint                           |                        | epoch ms; null = still at work                  |
| `note`        | text NOT NULL DEFAULT `''`       |                        | e.g. "Homeoffice"                               |
| `unresolved`  | boolean NOT NULL DEFAULT `false` |                        | forgot to clock out; not counted in the balance |
| `created_at`  | bigint NOT NULL                  |                        | epoch ms                                        |
| `updated_at`  | bigint NOT NULL                  |                        | epoch ms                                        |

Unique: `(user_id, date)` where `clocked_out is null`. Indexes: `(user_id, date)`.

### `work_time_contracts`

The history of a person's target hours. A contract applies until the `valid_from`
of the next one.

| Column                | Type                       | References, on delete  | Description                                              |
| --------------------- | -------------------------- | ---------------------- | -------------------------------------------------------- |
| `id`                  | text PK                    |                        | `wtc-…`                                                  |
| `user_id`             | text NOT NULL              | users, cascade         |                                                          |
| `org_id`              | text NOT NULL              | organizations, cascade |                                                          |
| `valid_from`          | bigint NOT NULL            |                        | local midnight, epoch ms: the contract applies from here |
| `weekly_hours_target` | double precision NOT NULL  |                        | hours per week; 0 = left the company                     |
| `note`                | text NOT NULL DEFAULT `''` |                        | e.g. "Eintritt", "30h Teilzeit"                          |
| `leave_days_per_year` | double precision           |                        | null = the organisation's `default_leave_days`           |
| `work_days`           | text                       |                        | JSON as in `organizations`; null = the organisation's    |
| `employer`            | text NOT NULL DEFAULT `''` |                        | name of the employer, in a personal organisation         |
| `created_at`          | bigint NOT NULL            |                        | epoch ms                                                 |

### `work_models`

Named groups of a team organisation with a recording mode and defaults for new
contracts (specs/012). They are no permission roles.

| Column         | Type             | References, on delete  | Description                                            |
| -------------- | ---------------- | ---------------------- | ------------------------------------------------------ |
| `id`           | text PK          |                        | `wm-…`                                                 |
| `org_id`       | text NOT NULL    | organizations, cascade |                                                        |
| `name`         | text NOT NULL    |                        | unique in the organisation, upper and lower case alike |
| `weekly_hours` | double precision |                        | default for new contracts; null = the organisation's   |
| `work_days`    | text             |                        | the same                                               |
| `leave_days`   | double precision |                        | the same                                               |
| `created_by`   | text             | users, set null        |                                                        |
| `created_at`   | bigint NOT NULL  |                        | epoch ms                                               |
| `updated_at`   | bigint NOT NULL  |                        | epoch ms                                               |

Unique: `(org_id, lower(name))`.

### `recording_modes`

How working time is recorded, from a day on: the default of the organisation and
of each model.

| Column       | Type                 | References, on delete  | Description                                                            |
| ------------ | -------------------- | ---------------------- | ---------------------------------------------------------------------- |
| `id`         | text PK              |                        | `rm-…`                                                                 |
| `org_id`     | text NOT NULL        | organizations, cascade |                                                                        |
| `model_id`   | text                 | work_models, cascade   | null = the default of the organisation                                 |
| `valid_from` | timestamptz NOT NULL |                        | local midnight: from this day on                                       |
| `mode`       | text NOT NULL        |                        | `entries` (working time from the time entries) or `clock` (Stempeluhr) |
| `created_by` | text                 | users, set null        |                                                                        |
| `created_at` | bigint NOT NULL      |                        | epoch ms                                                               |

Unique: `(org_id, valid_from)` where `model_id is null`, `(model_id, valid_from)` where `model_id is not null`.

### `work_assignments`

A person's model and own recording mode, from a day on. The mode of a day comes
from the person, else the model, else the organisation, else it is `entries`.

| Column       | Type                 | References, on delete  | Description                                                       |
| ------------ | -------------------- | ---------------------- | ----------------------------------------------------------------- |
| `id`         | text PK              |                        | `wa-…`                                                            |
| `org_id`     | text NOT NULL        | organizations, cascade |                                                                   |
| `user_id`    | text NOT NULL        | users, cascade         |                                                                   |
| `valid_from` | timestamptz NOT NULL |                        | local midnight: from this day on                                  |
| `model_id`   | text                 | work_models, refuse    | null = no model; a model in use cannot be deleted                 |
| `mode`       | text                 |                        | `entries` or `clock`; null = the model's, else the organisation's |
| `created_by` | text                 | users, set null        |                                                                   |
| `created_at` | bigint NOT NULL      |                        | epoch ms                                                          |

Unique: `(org_id, user_id, valid_from)`. Indexes: `(org_id, model_id)`.

## Leave, holidays and absences

### `leaves`

A leave is a range of calendar days with one status. It is withdrawn, never
deleted (specs/010).

| Column          | Type                             | References, on delete  | Description                                            |
| --------------- | -------------------------------- | ---------------------- | ------------------------------------------------------ |
| `id`            | text PK                          |                        | `lv-…`                                                 |
| `org_id`        | text NOT NULL                    | organizations, cascade |                                                        |
| `user_id`       | text NOT NULL                    | users, cascade         |                                                        |
| `date_from`     | timestamptz NOT NULL             |                        | local midnight of the first day                        |
| `date_to`       | timestamptz NOT NULL             |                        | local midnight of the last day                         |
| `half_start`    | boolean NOT NULL DEFAULT `false` |                        | the first day counts half                              |
| `half_end`      | boolean NOT NULL DEFAULT `false` |                        | the last day counts half                               |
| `status`        | text NOT NULL                    |                        | `requested`, `approved`, `declined` or `withdrawn`     |
| `note`          | text NOT NULL DEFAULT `''`       |                        |                                                        |
| `decision_note` | text NOT NULL DEFAULT `''`       |                        |                                                        |
| `decided_by`    | text                             | users, set null        |                                                        |
| `decided_at`    | bigint                           |                        | epoch ms                                               |
| `created_by`    | text                             | users, set null        |                                                        |
| `created_at`    | bigint NOT NULL                  |                        | epoch ms                                               |
| `updated_at`    | bigint NOT NULL                  |                        | epoch ms                                               |
| `version`       | integer NOT NULL DEFAULT `1`     |                        | every change raises it; an old version gets a conflict |

Indexes: `(org_id, user_id, date_from)`, `(org_id, status)`.

### `leave_years`

What is set by hand for a person and a year; a missing row means everything is
computed.

| Column            | Type                       | References, on delete  | Description                                                                 |
| ----------------- | -------------------------- | ---------------------- | --------------------------------------------------------------------------- |
| `user_id`         | text (PK)                  | users, cascade         |                                                                             |
| `org_id`          | text (PK)                  | organizations, cascade |                                                                             |
| `year`            | integer (PK)               |                        |                                                                             |
| `override_days`   | double precision           |                        | entitlement set by hand; null = from the contracts                          |
| `override_note`   | text NOT NULL DEFAULT `''` |                        |                                                                             |
| `carry_in`        | double precision           |                        | carry-over into this year set by hand; null = computed from the year before |
| `carryover_until` | text                       |                        | `YYYY-MM-DD`; null = the organisation's deadline                            |
| `updated_by`      | text                       | users, set null        |                                                                             |
| `updated_at`      | bigint NOT NULL            |                        | epoch ms                                                                    |

### `leave_adjustments`

| Column         | Type                       | References, on delete  | Description                                                                      |
| -------------- | -------------------------- | ---------------------- | -------------------------------------------------------------------------------- |
| `id`           | text PK                    |                        | `ladj-…`                                                                         |
| `user_id`      | text NOT NULL              | users, cascade         |                                                                                  |
| `org_id`       | text NOT NULL              | organizations, cascade |                                                                                  |
| `year`         | integer NOT NULL           |                        |                                                                                  |
| `kind`         | text NOT NULL              |                        | `previous_employer` (§ 6 BUrlG), `payout`, `correction` or `forfeiture`          |
| `days`         | double precision NOT NULL  |                        | signed change of the available days; `previous_employer`: the days granted there |
| `effective_on` | timestamptz                |                        | the day it refers to                                                             |
| `note`         | text NOT NULL DEFAULT `''` |                        |                                                                                  |
| `created_by`   | text                       | users, set null        |                                                                                  |
| `created_at`   | bigint NOT NULL            |                        | epoch ms                                                                         |

Indexes: `(org_id, user_id, year)`.

### `special_days`

Own holidays and closures of the organisation or of one person.

| Column       | Type                             | References, on delete  | Description                           |
| ------------ | -------------------------------- | ---------------------- | ------------------------------------- |
| `id`         | text PK                          |                        | `sd-…`                                |
| `org_id`     | text NOT NULL                    | organizations, cascade |                                       |
| `user_id`    | text                             | users, cascade         | null = everybody in the organisation  |
| `kind`       | text NOT NULL                    |                        | `holiday` or `closure`                |
| `half_day`   | boolean NOT NULL DEFAULT `false` |                        |                                       |
| `date_from`  | timestamptz NOT NULL             |                        | local midnight of the first day       |
| `date_to`    | timestamptz NOT NULL             |                        | local midnight of the last day        |
| `yearly`     | boolean NOT NULL DEFAULT `false` |                        | every year on this date; one day only |
| `note`       | text NOT NULL DEFAULT `''`       |                        |                                       |
| `created_by` | text                             | users, set null        |                                       |
| `created_at` | bigint NOT NULL                  |                        | epoch ms                              |

Indexes: `(org_id, date_from)`.

### `work_absences`

Single days of sickness and other absences. Rows with `vacation` or `holiday` are
older than `leaves` and `special_days`; migration 0006 copied them there, and the
copies count.

| Column       | Type                             | References, on delete  | Description                                                  |
| ------------ | -------------------------------- | ---------------------- | ------------------------------------------------------------ |
| `id`         | text PK                          |                        | `abs-…`                                                      |
| `org_id`     | text NOT NULL                    | organizations, cascade |                                                              |
| `user_id`    | text                             | users, cascade         | null = an old holiday of the whole organisation              |
| `date`       | timestamptz NOT NULL             |                        | local midnight of the day                                    |
| `type`       | text NOT NULL                    |                        | `sick` or `other`; `vacation` and `holiday` only in old rows |
| `half_day`   | boolean NOT NULL DEFAULT `false` |                        |                                                              |
| `note`       | text NOT NULL DEFAULT `''`       |                        |                                                              |
| `created_at` | bigint NOT NULL                  |                        | epoch ms                                                     |

### `holiday_regions`

Countries and their parts for the holiday import.

| Column             | Type            | Description                            |
| ------------------ | --------------- | -------------------------------------- |
| `id`               | text PK         |                                        |
| `country_code`     | text NOT NULL   | e.g. `DE`                              |
| `country_name`     | text NOT NULL   |                                        |
| `subdivision_code` | text            | e.g. `DE-BY`; null = the whole country |
| `subdivision_name` | text            |                                        |
| `last_synced_at`   | bigint          | epoch ms                               |
| `created_at`       | bigint NOT NULL | epoch ms                               |

### `imported_holidays`

| Column      | Type                             | References, on delete    | Description  |
| ----------- | -------------------------------- | ------------------------ | ------------ |
| `id`        | text PK                          |                          |              |
| `region_id` | text NOT NULL                    | holiday_regions, cascade |              |
| `date`      | text NOT NULL                    |                          | `YYYY-MM-DD` |
| `name`      | text NOT NULL                    |                          |              |
| `type`      | text NOT NULL DEFAULT `'public'` |                          |              |

Unique: `(region_id, date, name)`.

### `org_holiday_regions`

| Column      | Type      | References, on delete    | Description |
| ----------- | --------- | ------------------------ | ----------- |
| `org_id`    | text (PK) | organizations, cascade   |             |
| `region_id` | text (PK) | holiday_regions, cascade |             |

### `holiday_sync_config`

| Column             | Type                                | Description                                         |
| ------------------ | ----------------------------------- | --------------------------------------------------- |
| `id`               | text PK                             | one row, `main`                                     |
| `cron_schedule`    | text NOT NULL DEFAULT `'0 2 * * 0'` | weekly, Sunday 02:00                                |
| `is_active`        | boolean NOT NULL DEFAULT `false`    |                                                     |
| `years_ahead`      | integer NOT NULL DEFAULT `2`        | how many years ahead to import                      |
| `last_run_at`      | bigint                              | epoch ms                                            |
| `last_run_status`  | text                                |                                                     |
| `last_run_message` | text                                |                                                     |
| `claimed_slot_at`  | bigint                              | the latest slot a replica claimed: one run per slot |
| `updated_at`       | bigint NOT NULL                     | epoch ms                                            |

## Files

The rows; the files themselves are in the storage
([docker.md](docker.md#configuration)).

### `documents`

| Column       | Type             | References, on delete  | Description                                               |
| ------------ | ---------------- | ---------------------- | --------------------------------------------------------- |
| `id`         | text PK          |                        | `doc-…`                                                   |
| `project_id` | text             | projects, cascade      | always set; attachments follow the project of their entry |
| `entry_id`   | text             | time_entries, cascade  | null = document of the project                            |
| `org_id`     | text NOT NULL    | organizations, cascade |                                                           |
| `user_id`    | text NOT NULL    | users, cascade         |                                                           |
| `filename`   | text NOT NULL    |                        |                                                           |
| `mime_type`  | text NOT NULL    |                        |                                                           |
| `size`       | integer NOT NULL |                        | bytes                                                     |
| `created_at` | bigint NOT NULL  |                        | epoch ms                                                  |
| `key_id`     | text             | api_keys, set null     | the API key, if an agent attached it                      |

Indexes: `(entry_id)`, `(org_id, project_id)`.

### `screenshots`

| Column        | Type             | References, on delete  | Description                          |
| ------------- | ---------------- | ---------------------- | ------------------------------------ |
| `id`          | text PK          |                        | `sc-…`                               |
| `user_id`     | text NOT NULL    | users, cascade         |                                      |
| `org_id`      | text NOT NULL    | organizations, cascade |                                      |
| `project_id`  | text             | projects, set null     | the active project when it was taken |
| `captured_at` | bigint NOT NULL  |                        | epoch ms                             |
| `width`       | integer NOT NULL |                        |                                      |
| `height`      | integer NOT NULL |                        |                                      |
| `size`        | integer NOT NULL |                        | bytes                                |

Indexes: `(org_id, user_id)`.

## Agents and reports

### `api_keys`

Personal keys for the MCP service ([agent-bridge.md](agent-bridge.md)).

| Column                   | Type                             | References, on delete  | Description                                                        |
| ------------------------ | -------------------------------- | ---------------------- | ------------------------------------------------------------------ |
| `id`                     | text PK                          |                        | `key-…`                                                            |
| `user_id`                | text NOT NULL                    | users, cascade         |                                                                    |
| `org_id`                 | text NOT NULL                    | organizations, cascade | a key works in one organisation                                    |
| `name`                   | text NOT NULL                    |                        |                                                                    |
| `lookup`                 | text NOT NULL UNIQUE             |                        | 16 hex characters, the visible part `atk_<lookup>`                 |
| `secret_hash`            | text NOT NULL                    |                        | SHA-256 of the secret, never the secret                            |
| `scopes`                 | jsonb NOT NULL                   |                        | `read` always; `describe`, `book`, `clock`, `masterdata` as chosen |
| `write_window_days`      | integer NOT NULL DEFAULT `14`    |                        | days back the key may write, capped by the organisation            |
| `write_window_unlimited` | boolean NOT NULL DEFAULT `false` |                        | personal organisations only: no lower bound                        |
| `expires_at`             | bigint NOT NULL                  |                        | epoch ms; the last second of the year 9999: no end                 |
| `created_at`             | bigint NOT NULL                  |                        | epoch ms                                                           |
| `last_used_at`           | bigint                           |                        | epoch ms                                                           |
| `revoked_at`             | bigint                           |                        | epoch ms                                                           |

Indexes: `(user_id, created_at)`.

### `mcp_requests`

Writing calls by request ID.

| Column       | Type            | References, on delete | Description                                                 |
| ------------ | --------------- | --------------------- | ----------------------------------------------------------- |
| `key_id`     | text (PK)       | api_keys, cascade     |                                                             |
| `request_id` | text (PK)       |                       | chosen by the agent: a retry gets the first answer          |
| `tool`       | text NOT NULL   |                       |                                                             |
| `result`     | jsonb           |                       |                                                             |
| `created_at` | bigint NOT NULL |                       | the last 24 hours are the daily limit; removed after 7 days |

Indexes: `(key_id, created_at)`.

### `agent_reports`

Reports of agents (`report_issue`) and people ("Fehler melden") to the developers
(specs/014).

| Column                | Type                            | References, on delete   | Description                                                           |
| --------------------- | ------------------------------- | ----------------------- | --------------------------------------------------------------------- |
| `id`                  | text PK                         |                         | `rep-…`                                                               |
| `number`              | serial NOT NULL UNIQUE          |                         | shown as `#42`                                                        |
| `source`              | text NOT NULL DEFAULT `'agent'` |                         | `agent` or `person`                                                   |
| `kind`                | text NOT NULL                   |                         | `bug`, `idea` or `note`                                               |
| `title`               | text NOT NULL                   |                         |                                                                       |
| `title_key`           | text NOT NULL                   |                         | the title without case and extra spaces: a repeat has the same        |
| `text`                | text NOT NULL                   |                         |                                                                       |
| `tool`                | text                            |                         | the call an agent reports on                                          |
| `arguments`           | text                            |                         |                                                                       |
| `result`              | text                            |                         |                                                                       |
| `status`              | text NOT NULL DEFAULT `'open'`  |                         | `open`, `done` or `discarded`                                         |
| `note`                | text                            |                         |                                                                       |
| `closed_at`           | bigint                          |                         | closed reports are removed after 180 days                             |
| `closed_by`           | text                            | users, set null         |                                                                       |
| `user_id`             | text                            | users, set null         |                                                                       |
| `key_id`              | text                            | api_keys, set null      | null for a person's report                                            |
| `org_id`              | text                            | organizations, set null |                                                                       |
| `person_name`         | text NOT NULL                   |                         | the names as text: a report outlives its key, person and organisation |
| `org_name`            | text                            |                         |                                                                       |
| `key_name`            | text                            |                         |                                                                       |
| `key_prefix`          | text                            |                         |                                                                       |
| `client`              | text NOT NULL                   |                         | the agent's program                                                   |
| `app_version`         | text NOT NULL                   |                         |                                                                       |
| `count`               | integer NOT NULL DEFAULT `1`    |                         | how often it was sent                                                 |
| `created_at`          | bigint NOT NULL                 |                         | epoch ms                                                              |
| `last_at`             | bigint NOT NULL                 |                         | last sent                                                             |
| `gitea_issue`         | integer                         |                         | number of the issue, once postgate forwarded it                       |
| `gitea_url`           | text                            |                         | its address                                                           |
| `postgate_ticket`     | text                            |                         | postgate's ticket                                                     |
| `postgate_number`     | integer                         |                         | its number there                                                      |
| `postgate_deleted_at` | bigint                          |                         | postgate deleted the ticket: a repeat starts a new report             |
| `page`                | text                            |                         | a person's report: path it came from                                  |
| `browser`             | text                            |                         | a person's report                                                     |
| `screenshot_type`     | text                            |                         | null = no screenshot (`reports/<id>` in the storage)                  |
| `screenshot_size`     | integer                         |                         | bytes                                                                 |

Indexes: `(status, last_at)`, `(user_id, created_at)`, `(key_id, title_key)`, `(closed_at)`, `(gitea_issue)`, `(postgate_ticket)`.

### `agent_report_sends`

One row per accepted `report_issue` call.

| Column       | Type                             | References, on delete  | Description                                   |
| ------------ | -------------------------------- | ---------------------- | --------------------------------------------- |
| `id`         | text PK                          |                        | `rps-…`                                       |
| `report_id`  | text NOT NULL                    | agent_reports, cascade |                                               |
| `key_id`     | text                             | api_keys, set null     |                                               |
| `request_id` | text NOT NULL                    |                        | unique per key: a retry gets the first answer |
| `at`         | bigint NOT NULL                  |                        | the last 24 hours are the daily limit         |
| `repeat`     | boolean NOT NULL                 |                        | not the first one of its report               |
| `reopened`   | boolean NOT NULL DEFAULT `false` |                        | it opened a closed report again               |
| `text`       | text                             |                        | of a repeat; null for the first               |
| `tool`       | text                             |                        |                                               |
| `arguments`  | text                             |                        |                                               |
| `result`     | text                             |                        |                                               |
| `answer`     | jsonb NOT NULL                   |                        | what the tool answered                        |

Unique: `(key_id, request_id)`. Indexes: `(key_id, at)`, `(report_id, at)`.

### `agent_report_jobs`

What still has to reach postgate, in the order of `id` (specs/016).

| Column       | Type                         | References, on delete  | Description                                                                    |
| ------------ | ---------------------------- | ---------------------- | ------------------------------------------------------------------------------ |
| `id`         | bigserial PK                 |                        | order of the jobs                                                              |
| `report_id`  | text NOT NULL                | agent_reports, cascade |                                                                                |
| `action`     | text NOT NULL                |                        | `create` (submit) or `append` (a repeat); the other values are old and dropped |
| `body`       | text                         |                        |                                                                                |
| `attempts`   | integer NOT NULL DEFAULT `0` |                        |                                                                                |
| `next_at`    | bigint NOT NULL              |                        | next attempt                                                                   |
| `last_error` | text                         |                        |                                                                                |
| `created_at` | bigint NOT NULL              |                        | epoch ms                                                                       |

Indexes: `(next_at)`, `(report_id, id)`.

### `agent_report_updates`

What postgate told about a report.

| Column      | Type            | References, on delete  | Description                                 |
| ----------- | --------------- | ---------------------- | ------------------------------------------- |
| `id`        | bigserial PK    |                        |                                             |
| `report_id` | text NOT NULL   | agent_reports, cascade |                                             |
| `seq`       | bigint NOT NULL |                        | number of the update in postgate's feed     |
| `kind`      | text NOT NULL   |                        | `reply`, `status`, `forwarded` or `deleted` |
| `status`    | text            |                        | the status after it                         |
| `text`      | text            |                        |                                             |
| `author`    | text            |                        |                                             |
| `issue_url` | text            |                        |                                             |
| `at`        | bigint NOT NULL |                        | epoch ms                                    |

Indexes: `(report_id, at)`.

## Counters

### `rate_counters`

Failed sign-ins and the limits of `/mcp`, shared by all replicas
(`backend/crates/platform/src/counters.rs`). The table is `UNLOGGED`: after a crash of
the database it is empty, and a lost counter costs nothing. Expired rows are removed every minute.

| Column       | Type             | Description                                                   |
| ------------ | ---------------- | ------------------------------------------------------------- |
| `key`        | text PK          | what is counted, e.g. `acta:rl:login:<sha256 of the address>` |
| `count`      | integer NOT NULL |                                                               |
| `expires_at` | bigint NOT NULL  | end of the window, epoch ms                                   |

Indexes: `(expires_at)`.
