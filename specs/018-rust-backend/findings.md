# Findings while porting

Bugs of the old backend found on the way. Ported as they are unless it says
otherwise; each is a decision of its own later.

## Working time and leave

| Where (old code) | What | New backend |
| --- | --- | --- |
| `src/routes/+layout.server.ts:97` | "Yesterday" is midnight minus 24 h, compared with `=`: on the day after a clock change a forgotten clock-out is not found | **fixed**: the day before by the calendar |
| `src/lib/server/entries-query.ts:18` | The 90-day window starts an hour off when a clock change lies inside | gone with the window |
| `src/lib/leave/format.ts:38` | The comment promises 24/12/2026 in English, the code writes 12/24/2026 | as before |
| `src/lib/server/leave.ts` `loadSpecialDays` | No `ORDER BY`: with two special days of one kind on one day chance decides | **fixed**: by kind, then id |
| `leave_years.carryover_until` | A deadline the month does not have (`02-30`) is shown as 1 or 2 March, but counted to the end of February | **changed**: shown as the last day of the month; balances are the same, the reminder moves by 1–2 days |
| `routers/holidays.ts:52` | An empty cron expression is accepted and then means "every minute" | as before |
| `holidays.ts:274` | The default schedule (Sunday 02:00) has no slot on the Sunday the clock goes forward and two when it goes back | as before |
| `leave-requests.ts:377` | Loads on the pool while holding a connection: a full pool can block | **fixed** |
| `leave-requests.ts` | If a notification fails after the commit, the call answers 500 although the leave is saved; the same in the entries and timer routers | as before |
| Days that do not exist (`2026-02-30`) | Rolled over into March | **changed**: refused |
| `routers/attendance.ts` `history` | No limit on the range | as before |
| `routers/attendance.ts` `correctRecord`, `deleteRecord` | Publish no event: other open pages stay as they were | as before |
| `routers/attendance.ts` `resolveUnresolved` | Does not check that the record is still open | as before |
| `routers/recording.ts` `setPerson` | Assignment and contract without a transaction | as before |
| `work-contracts.ts:27` | Id from `Date.now()`: two in one millisecond collide | **fixed** |
| `reminders.ts` `remindMissingTime` | One organisation with broken `work_days` stops the reminders for all | **fixed** |
| `routes/attendance` | Everybody sees the button that deletes a recorded session, but only admins of the organisation may use it: a member gets a refusal | as before, still to decide which of the two is meant |
| `routers/attendance.ts` `correctRecord` | A session may end before it starts | as before |
| `routes/settings/worktime` | The column "Personen" of the models sticks out of the card at 1360 px | as before |

## Entries and timer

| Where (old code) | What | New backend |
| --- | --- | --- |
| `routers/entries.ts`, `timer.ts` | **`activityId` is not held against the organisation**: another organisation's activity is accepted | **fixed**, for the timer too; an entry that already has one stays editable |
| `routers/entries.ts` | `durationSec` has no lower bound: negative values are booked | **fixed** |

## Agents and reports

| Where (old code) | What | New backend |
| --- | --- | --- |
| `src/lib/agent/report.ts` `NAMED` | **Some secrets are not masked in reports that go to postgate**: quoted values with a space, `,`, `;`, `&` or `}` (`"password": "a b"`), JSON inside a JSON string, names with a prefix (`my_password=`); of an unquoted `password=abc,def` the part `,def` stays readable; of `Authorization: Basic …` the credentials do | **fixed**. Still not recognised: names of other words (`Passwort:`, `secret_key=`) and passwords in addresses (`postgres://user:pw@host`) |
| `src/lib/agent/time-input.ts:73-76` | Local times without an offset are wrong around the start of summer time: in Berlin on 2026-03-29 `01:30` is read as 00:30; in autumn `02:30` is the later one, the comment says the earlier | as before |
| `src/lib/agent/time-input.ts` `parseInstant` | `2026-02-31T10:00` becomes 3 March, offsets like `+99:99` pass, years below 100 become 19xx | as before |
| (difference) numbers with more than 19 digits in a report's JSON | last digit | differs, harmless |
| (difference) `Accept-Language` with an empty `q=` | other order | differs, harmless |
| `src/lib/server/api-keys.ts` `createKey` | Counts, then inserts without a lock: two calls at once pass the limit of 20 keys | **fixed** (lock per person) |
| `src/lib/server/agent-reports.ts` `sendPersonReport` | If notifying the platform admins fails after the commit, the screenshot of the stored report is deleted and the person sees an error | **fixed**: a failed notification is logged |

## Accounts and administration

| Where (old code) | What | New backend |
| --- | --- | --- |
| `routes/login/+page.server.ts:44`, `routes/register/+page.server.ts` | The address is compared as typed, though stored in lower case: `Nora@…` cannot sign in; signing up again with it says "Registrierung fehlgeschlagen" | **fixed** |
| `routes/login/+page.server.ts:44` | An unknown address answers faster than a wrong password, which tells who has an account | **fixed**: same work for both, unknown ones in a queue of their own |
| `memberships.ts:89,104,130` | Locks the own row, then all org admins: two admins leaving at once can deadlock, one gets a 500 | as before |
| `invites.ts:226,241` | Accepting an invitation switches the active organisation even while a timer runs; switching by hand refuses that | as before |
| `admin/users/+page.server.ts:167` | The check for the last platform admin before deleting takes no lock | as before |
| `admin/users`, `admin/organizations/[id]` | Accounts made there have no minimum length for the password | as before |
| `catch {}` in five form actions | Every database error is shown as "bereits vergeben" | **fixed**: only a taken name says so |
| `platform-settings.ts:83` | A patch is merged with a cache up to 10 s old | gone with the cache |
| `notifications.ts:59` | For kinds without a switch one deleted account fails the insert for all | as before |

## Files and exports

| Where (old code) | What | New backend |
| --- | --- | --- |
| `api/org/logo:63` | The old logo is deleted before the new one is stored | **fixed** |
| `api/documents:55`, `api/screenshots:27` | The file is stored before its row: a failed insert leaves an orphan | as before |
| `api/export/timesheet:75` | A name with a letter above U+00FF (`Łukasz`) gives a 500 | as before |
| `api/export/timesheet:31` | An unknown person is a 404 before the organisation is checked: one can tell whether an id exists | as before |
| `api/screenshots:17-33` | `projectId` is not held against the organisation; an unknown id is a 500 | as before |
| `api/documents:18`, `api/screenshots:15`, `api/org/logo:49` | A broken form is a 500 instead of a 400 | as before |
| `kostenkontrolle-export.ts` | A project called "History", or with `'` at the start or end of its sheet name, is a 500; an empty export has a table without a row, which Excel may want to repair | first as before, second **fixed** |
| (difference) `.xlsx` files | Empty texts are blank cells; page setup and default attributes are left out; texts over 32,767 characters are cut | harmless; compared by XML, not opened in Excel |

## Pages

| Where (old code) | What | Now |
| --- | --- | --- |
| `routes/team` | "Gesamtstunden" counts the last 90 days only | as before |
| `routes/projects` | The hours beside a project's budget are those of the last 90 days, the budget is for all time | as before |
| `routes/profile/notifications` | "Erinnern nach" offers 1 to 12 hours, 1 to 24 are allowed | as before |
| `routes/register`, `routes/onboarding` | A newly registered person who opens a join link lands in the setup and loses the link | as before |
| (difference) a page one may not see | answered with HTTP 403 | the app is static: 200, the page says it, its calls are refused with 403 |
| `SetupWizard.svelte` | A second customer or project typed into the setup was ignored, although the text offers it | **fixed**: a new name is stored, an empty form or a known name goes on |
| `routes/+layout.svelte` | The day's summary in the navigation was missing in English: it looked for the German title of the section | **fixed** |
| `routes/+layout.server.ts` | Colleagues, settings and today's clock were read with every click | the frame serves 30 s, then it is renewed behind the page; a new day at once (`lib/frame.ts`) |

## The program and its surroundings

| What | Before | New backend |
| --- | --- | --- |
| Clients that open a connection and send next to nothing | Node gave up after 60 to 300 s | no limit of its own, the proxy in front has them (`docu/deploy/docker.md`) |
| Calls to S3 | gave up after 300 s | the same, set in `server/src/lib.rs` |
| The language before the sign-in | the server read the cookie `locale` | kept in the browser (`routes/+layout.ts`); the cookie still tells the server |

## `/mcp`

| Where (old code) | What | New backend |
| --- | --- | --- |
| `mcp/tools/book.ts:212`, `mcp/tools/timer.ts:80` | The budget check runs after the commit: if it fails, the agent gets an error for a booking that stands | **fixed**: a failed check is logged |
| (difference) a request with `Content-Type: text/plain` | accepted | 415 |
| (difference) the same id twice in one batch | answered once | answered twice |
| (difference) platform switches | take effect after up to 10 s | at once |
