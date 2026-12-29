# Changelog

What changes in ActaTempus, for the people who work with it. Versions follow
[Semantic Versioning](https://semver.org/). The German version is
[CHANGELOG.de.md](CHANGELOG.de.md); both have the same versions. A tag
`vX.Y.Z` on `main` builds the image and creates the release in Gitea, in
English and German (process: `docu/release.md`).

## [Unreleased]

### New

- **API keys without an end:** under “Valid for” you can now also choose “No end”. Such a key works
  until you revoke it, so nothing stops by surprise. 90 days stay the default.
- **News by mail:** under **My account → Notifications** you choose what also comes by mail: at once,
  once a day in one mail, or never. Without a choice you get at once what somebody waits for, such as
  a request for leave. Confirm your address there once. For operators: this needs a mail server, and
  `ORIGIN` for the links.
- **You hear when your account changes:** a new password, a new way to sign in or a new access of a
  program is always told to you, with what to do if it was not you.

### Improved

- Mails with a code now look like ActaTempus, in light and dark.
- **Agents say which computer is closed:** when ActaTempus Desktop is connected but does not give out
  its day, your agent now names the computer and the switch that is off, instead of only finding
  nothing.

### Fixed

- The headings of the project table no longer overlap.

## [1.0.0] – 2026-12-27

### New

- **Connect Claude and ChatGPT without a key:** enter the address of ActaTempus there, sign in in
  the browser, click “Allow”. Under **Profile → Programs** you see everything that is connected, each
  device with its own name, and can disconnect it there. API keys stay for scripts and for
  programs that cannot do this.
- **Claude knows what you did at the computer:** with ActaTempus Desktop your agent can ask which
  programs and windows you worked in, and finds what is not booked yet. Only when you release it
  twice: in the desktop program, and with the right “Read from the computer” under
  **Profile → Programs**. ActaTempus only hands the answer on and does not keep it.
- **Delete your account yourself:** under **My account** you delete your account for good, with
  your personal workspace and every organisation that has nobody else. It says there before what is
  deleted. What you recorded in an organisation with others stays with it, under your name.
- **Imprint and privacy statement:** operators can link theirs (`IMPRINT_URL`, `PRIVACY_URL`).
- **A ready-made image for Docker and Kubernetes:** every release is at
  `ghcr.io/avrilogic/acta-tempus`, nobody has to build it any more. Compose file and Helm chart
  take it by themselves; whoever builds an image sets `IMAGE` or `image.repository`.
- **Clock in and out from other programs:** an API key can get the new right “Clock in and out”.
  ActaTempus Desktop then clocks you in and out, also later when you were offline. The right
  is off until you switch it on under **Profile → Programs**.
- **Create organisations yourself:** when you sign up, choose “For my team”, give the
  organisation a name and an address, then invite the others. With an account you can do it
  later, too, under **Profile → Organisations**.
- **Forgotten password:** a code by e-mail is enough for a new one. It also confirms the address
  when somebody signs up. Both are there where the operator has set a mail server.
- **Seats:** operators can set how many people an organisation can have. **Settings → Members**
  then shows the taken and the free seats. Without a number it stays unlimited. A page of the
  operator can set the number, too (`docu/seats.md`).
- **Sign in without another password:** where the operator has set up a sign-in provider, one
  click is enough. An account you already have can be connected, and under **My account** you see
  what else opens it.
- **Your organisation's own provider:** under **Settings → Sign-in** you connect Microsoft Entra
  ID, Google Workspace, Keycloak or any other service with OpenID Connect. Your people then come
  in with the account they already have with you, and if you like, only that way. It opens your
  organisation, never the other organisations of the same person (`docu/providers.md`).

### Improved

- **New licence:** ActaTempus is now under the Functional Source License (FSL-1.1-ALv2). You may
  still run and change it yourself, in a company, too, but not sell it as a competing product or
  service. After two years each version becomes Apache 2.0. Versions up to 0.5.0 stay under the
  AGPL-3.0.
- **Signing in and signing up** have a new, wider look. From the sign-in, the address of your
  organisation takes you straight to it.
- **Pauses for programs:** they now see how long the timer has really run, without its pauses.

### Fixed

- **Dates and hours in English:** the dashboard, the time grid, working time, customers, projects,
  team, contracts and screenshots showed German dates and decimal commas in the English interface,
  too. They now follow the chosen language. So do the texts that were always German: the setup
  after the sign-up, the hints of the quick search, the screen capture, weekly hours and working
  days, and some messages.
- **Error messages in English:** what the server refuses, such as a wrong password or leave that
  overlaps, was always said in German. It now follows your language as well.
- **Decimal comma in German:** the reports, the projects and the budgets of the customers wrote
  hours with a point.

## [0.5.0] – 2026-12-26

### New

- **ActaTempus on Windows:** one program, without Docker and without a database server.
  A double click starts it and opens the browser; `install` sets it up as a service, for
  others in the local network, too. It copies its database every day, and `backup` writes
  everything to another disk.
- **Without PostgreSQL:** a single installation keeps its data in a file when you name no
  database. For several servers side by side it stays PostgreSQL.
- **From the file to PostgreSQL:** `acta-tempus move-to postgres://…` takes everything along
  when an installation grows: people, entries with their history, leave, API keys. All or
  nothing, and the file stays as it was.
- **An address for your organization:** your people sign in under your name and
  logo and land in your organization right away, whichever one was open before. The address is under
  **Settings**, ready to copy.
- **Pictures with a booking:** ActaTempus DVR sends screenshots that you keep in
  its gallery along when it books that time. They lie at the entry like any other
  attachment. The key needs the right to book.

### Improved

- **Fonts from our own server:** ActaTempus no longer loads its fonts from Google.

### Fixed

- **Empty page during an update:** whoever opened ActaTempus in the seconds in
  which a new version took over could get an empty page. It now loads again by
  itself.

## [0.4.0] – 2026-12-26

### New

- **Lock accounts:** platform admins lock and unlock accounts under
  Admin → Users. A locked person is signed out everywhere at once, cannot
  sign in, and their API keys stop working until the account is unlocked.
  Nothing is deleted, and a running timer keeps running.

### Improved

- **Much faster:** ActaTempus has a new engine. A page now loads only what it
  shows, and a click no longer fetches the entries of the last 90 days again.
  Nothing about the operation has changed, and nobody has to sign in again.

- **Simpler to run:** ActaTempus is now a single small program with
  PostgreSQL beside it; Node and Valkey are no longer needed. An existing
  database is taken over at the first start.

- **Choosing a date:** month and year are now chosen from the same list as
  everywhere else, and in low windows the whole calendar stays within reach.

- **A new password signs out your other devices:** changing your password
  ends every other sign-in of yours; the device you change it on stays signed
  in. When an admin sets somebody's password, that person is signed out
  everywhere. A running timer keeps running.

### Fixed

- **Sign-ins in the database:** the database held the key of every open
  sign-in in plain text, so a copy of it was enough to use them. It now holds
  only a hash. Nobody has to sign in again because of this.

- **Secrets in reports:** passwords and keys in a report to the developers are
  now blacked out completely, also with spaces or commas in them, inside
  nested data and under names like `db_password`. Part of them could stay
  readable before.

- **Activities of other organisations:** entries and the timer take only
  activities of your own organisation, and no negative duration.

- **API keys:** when agent access is turned off, the page now says where to
  turn it on; admins of the organisation get there with one click. A new key
  comes with the finished command for Claude Code, each part with its own copy
  button.

- **Setup:** a second customer or project typed there is now stored; until now
  it was lost without a word.

- **Summary of the day in English:** the day's summary in the navigation was
  missing when the app was set to English.

- **Live updates after an update of the app:** pages that were open while
  ActaTempus was updated no longer heard about changes on other devices until
  they were reloaded. They now reconnect by themselves and show the current
  state.

- **Signing in:** a prepared link to the sign-in page could lead to a foreign
  website after signing in. Signing in now always leads to a page of
  ActaTempus.

## [0.3.0] – 2026-12-11

### New

- **Agents manage master data:** with the new right "Master data", agents
  create and change customers, projects and activities; nothing is deleted
  through agents. In team organisations only people who manage master data
  themselves may grant it. Every key now reads projects with budget, booked
  hours, lead and description, plus customers and activities.
- **Master-data history:** projects, customers and activities show in their
  edit dialog who changed what and when. An agent's changes are marked and can
  be taken back as long as nobody has changed the row since and nothing uses a
  newly created project, customer or activity yet.
- **Answers to your reports:** reports go to postgate, the developers'
  inbox. When they answer, mark a report done or decline it, you get a
  notification, and the answer shows under the report in your profile
  ("Your reports").

### Improved

- **Reports no longer go to Gitea by themselves:** reports from agents and
  from "Report a bug" first land in postgate. A person checks each one there
  for personal data (edits the text, blacks out the screenshot) and only then
  forwards it to Gitea. Developers' agents see a report only after that
  forward. Repeats of the same report are added to it. Reports sent before
  keep their Gitea issue.
- **Write window in your personal organisation:** a key may edit every past
  day there ("Unlimited", the default for new keys); never the future and
  never transferred entries.
- **Calendar:** the week's hour column zooms like a chart axis: drag down to
  stretch the time axis, up to shrink it, double click for 100 %. Dragging
  free time or holding the middle mouse button pans the week; an entry is
  still moved by dragging it.
- When customers, projects or activities change, the open pages of every
  member of the organisation reload.

### Fixed

- Time tracking: a day's entries in the week grid open in a card at the cell.
  The columns no longer shift and nothing is cut off, however long a
  description is.
- A project only accepts customers and leads of its own organisation. Names,
  short names, cities, colours, budgets and descriptions are checked against
  their limits, and a customer's short name is derived the same way on create
  and on change.

## [0.2.0] – 2026-12-11

### New

- **Agents:** with a personal API key (Profile → API keys) an agent such as
  Claude works in ActaTempus with you: it reads your day, describes and splits
  entries, books gaps and starts, stops and switches the timer. What it
  changes carries the agent marker and can be taken back.
- **Report a problem:** in the user menu, with a screenshot if you like.
  Reports from people and agents reach the developers as issues.
- **Calendar:** week, month and year with your entries. Entries move with the
  mouse, and the context menu can undo everything. The week's time axis
  stretches up to 800 %, and hovering an entry shows a card with project,
  customer, times and description.
- **Leave:** enter leave in the calendar, a leave account with carry-over and
  year end, approval by the organisation, a team view and a printable leave
  certificate.
- **Working time:** per person a time clock or recording from the entries.
  Switching to the next task leaves no gap, breaks stay breaks, and the day's
  balance points out the break rules of the German Working Hours Act.
- **Timer:** the same on every device, can start at an earlier time and be
  changed while it runs.
- **Date and time:** own input fields that understand short forms typed on the
  keyboard, with a calendar and a time picker, as a sheet from below on
  phones.
- **Organisations:** several organisations per account, invitations and join
  links, documents, notifications.
- **Language:** interface in German and English.

### Improved

- ActaTempus runs with PostgreSQL and Valkey in several instances side by side
  (Docker Compose or Kubernetes).
- Password managers only fill in the sign-in, no other fields.

### Fixed

- Absence days balance to zero, half holidays halve the target hours.
- After registering you land on the right page again.

## [0.1.0] – 2026-09-05

### New

- Time tracking with a weekly grid and timer, projects and customers with
  budgets, attendance with a time clock, public holidays, export as timesheet
  and cost control (Excel), roles and rights, setup wizard.
