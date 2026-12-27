# Routes

Pages of the web app (`webui/src/routes/`), what they load, and the addresses the
program answers itself. UI texts are German or English, paths always English.

## The frame

`+layout.ts` runs before every page. It loads who is signed in, the organisation with
its master data and people, today's clock and the own entries of yesterday, today and
tomorrow (`webui/src/lib/frame.ts`); pages get them with `await parent()`. That
happens once at the start and again after `refreshAll()`, not on every navigation. Then
it decides:

| Who                                                        | Where to                                                                                                           |
| ---------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| a visitor                                                  | `/login?redirectTo=<path>`, except on `/login`, `/register`, `/forgot-password`, `/connect`, `/join/…`, `/enter/…` |
| an account that has not finished the setup                 | `/onboarding`                                                                                                      |
| an account without an organisation, no platform admin      | `/no-organization`; `/join/…`, `/enter/…`, `/profile`, `/notifications` stay open                                  |
| an account whose active organisation requires its provider | `/enter/<slug>?to=<path>`; `/join/…`, `/connect`, `/profile`, `/notifications` stay open                           |
| after the sign-in                                          | `redirectTo`, else `/`; accounts that are only platform admin go to `/admin`                                       |

A page only hides what is not allowed. The backend checks every call again
([auth-roles.md](auth-roles.md#checking-access)).

"Loads" names the functions of `webui/src/lib/calls/` that the page's `+page.ts`
calls; _in the page_ means that the component asks, because the answer depends on
what is chosen there.

## One domain

With `SITE_HOSTS` ([docker.md](docker.md#one-domain-for-the-app-and-the-organisations)) the
app is at `app.<host>`. `<host>` leads there, and `<slug>.<host>/<path>` to
`/enter/<slug>?to=<path>`.

## Visitors

| Path               | Purpose                                                                                                                      | Loads                                  |
| ------------------ | ---------------------------------------------------------------------------------------------------------------------------- | -------------------------------------- |
| `/login`           | sign in, or go to the sign-in of an organisation                                                                             | `signUpStatus`                         |
| `/forgot-password` | a new password with a code by mail; leads to `/login` where the installation sends none                                      | `signUpStatus`                         |
| `/register`        | create an account, with an organisation of its own or for one person; `?invite=<token>` joins an organisation with it        | `signUpStatus`, `getInvite`            |
| `/join/[token]`    | invitation or join link: join when signed in, else sign in or register                                                       | `getInvite`                            |
| `/enter/[slug]`    | address of an organisation: a member goes through to `?to=<path>` with it active, a visitor signs in under its name and logo | `getDoor`, `signUpStatus`, `switchOrg` |
| `/connect`         | back from a provider without an account here: connect one with its password, or go on to `/register?arrived=1`               | `getArrival`                           |

## Work

Open to everybody signed in with an organisation.

| Path                 | Purpose                                                                               | Loads                                                       |
| -------------------- | ------------------------------------------------------------------------------------- | ----------------------------------------------------------- |
| `/`                  | today's entries, hours of the week and month                                          | `listEntries`, `summarize`                                  |
| `/time`              | the week                                                                              | `summarize`; in the page: `listEntries`                     |
| `/projects`          | projects with budget and spent time                                                   | `summarize`                                                 |
| `/projects/[id]`     | one project with its last bookings and documents                                      | `loadProjectBookings`                                       |
| `/customers`         | customers                                                                             | `summarize`                                                 |
| `/reports`           | Auswertung: hours per person, project and activity, exports                           | in the page: `summarize`                                    |
| `/attendance`        | Arbeitszeit: clock, balance, the last 60 days; `?user=<id>` for `attendance:read:all` | `loadHistory`                                               |
| `/calendar`          | entries and leave by week, month, year and team                                       | in the page: `listEntries`, `summarize`, `loadMonth`, leave |
| `/leave/certificate` | Urlaubsbescheinigung to print (§ 6 BUrlG); `?year`, `?user`, `?start`                 | `leaveCertificate`                                          |
| `/documents`         | documents of projects and entries, screenshots                                        | `loadDocuments`                                             |
| `/team`              | people of the organisation; a solo account goes to `/`                                | `summarize`                                                 |
| `/notifications`     | all notifications                                                                     | in the page: `listNotifications`                            |
| `/changelog`         | "Was ist neu": the changelog built into the app                                       | –                                                           |
| `/onboarding`        | first setup                                                                           | –                                                           |
| `/no-organization`   | open invitations, field for a join link                                               | `listPendingInvites`                                        |

## My account

Open to everybody signed in, from the user menu.

| Path                     | Purpose                                                                            | Loads                                                       |
| ------------------------ | ---------------------------------------------------------------------------------- | ----------------------------------------------------------- |
| `/profile`               | profile, password, contracts; the working time settings of a personal organisation | `loadOwnContracts`, `loadSpecialDays`, `loadHolidayRegions` |
| `/profile/notifications` | which notifications, and when                                                      | `loadNotificationPrefs`                                     |
| `/profile/organizations` | switch, leave and join organisations                                               | `listPendingInvites`                                        |
| `/profile/api-keys`      | keys for agents ([agent-bridge.md](agent-bridge.md))                               | `listApiKeys`, `apiKeyOptions`                              |

## Organisation

`/settings/+layout.ts` asks for an organisation and `settings:read` (orgadmin, solo);
everybody else gets 403.

| Path                   | Purpose                                                                                                  | Loads                                   |
| ---------------------- | -------------------------------------------------------------------------------------------------------- | --------------------------------------- |
| `/settings`            | name, language, logo, screenshots; solo goes to activities                                               | –                                       |
| `/settings/users`      | members, invitations, join links, contracts; not for solo                                                | `listMembers`, `loadMemberWorktimes`    |
| `/settings/sign-in`    | the sign-in provider of the organisation                                                                 | `getOrgProvider`                        |
| `/settings/activities` | activities                                                                                               | –                                       |
| `/settings/worktime`   | target hours, recording modes, leave, special days, holidays; a personal organisation goes to `/profile` | `loadSpecialDays`, `loadHolidayRegions` |

## Platform

`/admin/+layout.ts` asks for `admin:access` (platform admins); everybody else gets 403.

| Path                        | Purpose                                                           | Loads                      |
| --------------------------- | ----------------------------------------------------------------- | -------------------------- |
| `/admin`                    | overview                                                          | `loadOverview`             |
| `/admin/organizations`      | organisations                                                     | `listOrgs`                 |
| `/admin/organizations/[id]` | one organisation and its members                                  | `getOrg`                   |
| `/admin/users`              | all accounts: create, lock, delete, make platform admin           | `listUsers`, `listOrgs`    |
| `/admin/holidays`           | holiday import                                                    | `loadHolidayImport`        |
| `/admin/settings`           | registration, uploads, MCP service, reports                       | `loadPlatformSettings`     |
| `/admin/agent-reports`      | reports of agents and people ([agent-bridge.md](agent-bridge.md)) | in the page: `listReports` |

`/dev/inputs` shows the date and time fields for the browser tests; outside the dev
server it answers only a browser that a test drives.

## HTTP addresses

What the program answers before the web app gets a request
(`backend/crates/server/src/http.rs`):

| Address                              | Who                           | What                                                           |
| ------------------------------------ | ----------------------------- | -------------------------------------------------------------- |
| `/acta.<area>.v1.<Service>/<Method>` | the `ACCESS` line of the call | the API: Connect, `POST`, binary protobuf (JSON works too)     |
| `/mcp`                               | API key, if switched on       | the MCP service ([agent-bridge.md](agent-bridge.md))           |
| `/healthz`                           | everybody                     | the program runs                                               |
| `/readyz`                            | everybody                     | the database answers and the program is not stopping, else 503 |

Files and exports have addresses of their own, because their bodies are not protobuf
(`backend/crates/files/src/http.rs`). All need the session cookie:

| Address                            | Who                                                                            | What                                                                 |
| ---------------------------------- | ------------------------------------------------------------------------------ | -------------------------------------------------------------------- |
| `POST /api/documents`              | entry: its owner or `entries:edit:any`; project: everybody in the organisation | upload a file or a note; platform switch, size limit and quota apply |
| `GET /api/documents/{id}`          | project: the organisation; entry: owner, uploader or `entries:read:all`        | the file; `?download` saves it instead of showing it                 |
| `POST /api/screenshots`            | everybody in the organisation, if it has screenshots switched on               | upload an own screenshot                                             |
| `GET /api/screenshots/{id}`        | who took it or `entries:read:all`, same condition                              | the picture                                                          |
| `GET /api/org/logo`                | the organisation                                                               | the logo                                                             |
| `POST /api/org/logo`               | `settings:manage`                                                              | replace it                                                           |
| `POST /api/reports`                | everybody signed in, if switched on                                            | "Fehler melden", with a screenshot if there is one                   |
| `GET /api/reports/{id}/screenshot` | who sent it, platform admins                                                   | its screenshot                                                       |
| `GET /api/export/timesheet`        | oneself, others with `entries:read:all`                                        | hours of a person (Excel); `?userId`, `?from`, `?to`                 |
| `GET /api/export/kostenkontrolle`  | `export:kostenkontrolle`                                                       | hours on a project (Excel); `?projectId`, `?from`, `?to`             |

Everything else is the web app: a file of the build, or `index.html`, whose router
takes over. The German addresses of before (`/zeiterfassung`, `/projekte`, `/kunden`,
`/auswertung`, `/stempeluhr`, `/kalender`, `/dokumente`, `/profil`, `/einstellungen`)
answer 301 to the English ones (`backend/crates/server/src/webui.rs`).

### Services

The contract is in `proto/acta/<area>/v1/`, who may call what in the `ACCESS` table of
the same area (`backend/crates/<area>/src/rpc.rs` or `src/rpc/`).

| Area       | Services                                                                                                                                                  |
| ---------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `accounts` | `SessionService`, `AccountService`, `ProfileService`, `InvitesService`, `NotificationsService`, `OrganizationService`, `PeopleService`, `AdminService`    |
| `entries`  | `EntriesService`, `TimerService`, `LiveService`, `MasterDataService`, `ProjectsService`, `CustomersService`, `ActivitiesService`                          |
| `worktime` | `AttendanceService`, `WorktimeService`, `WorktimeSpecialDaysService`, `WorktimeRecordingService`, `WorktimeModelsService`, `NotificationRemindersService` |
| `leave`    | `LeaveService`, `HolidaysService`                                                                                                                         |
| `files`    | `DocumentsService`, `ScreenshotsService`, `OrgService`                                                                                                    |
| `agents`   | `ApiKeysService`, `AgentReportsService`                                                                                                                   |
| `signup`   | `SignUpService`, `SetupService`                                                                                                                           |
