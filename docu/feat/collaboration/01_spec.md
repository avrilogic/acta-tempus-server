# Organisations, invitations, files and notifications — Spec

Status: implemented, live 2026-10-04 · Last updated: 2026-10-04

What must hold, not how it is built.

---

## 1. Problem

Feedback from the owner after the multi-role rollout (2026-10-04):

- **Uploads have no platform control.** Anyone who can register can upload
  documents and screenshots; the platform admin cannot switch it off or limit
  it.
- **Attachments are hard to reach.** Files can only be attached from the
  dashboard list and the project page. The entry dialog, where the work is
  described, has no upload. The documents page lists files, but cannot upload,
  preview, rename or filter by project, and a member sees every document of the
  organisation, including those on other people's entries.
- **One organisation per account.** A freelancer who works for two teams needs
  two accounts. Joining a team means an admin creates the account and hands
  over a password.
- **No invitations or join links.**
- **Notifications are a dead button.** The bell in the top bar does nothing.
- **Settings are mixed up.** User settings sit partly in the sidebar
  ("Profil"), organisation settings and platform settings use different
  layouts, and the user menu at the bottom only links to the profile.
- **Inconsistent forms.** Several screens still use native checkboxes, hand-made
  dropdowns and raw inputs instead of the shadcn-svelte components.

## 2. Goal

An account can belong to several organisations and switch between them; teams
grow through invitations and join links; files are a first-class part of a time
entry and a project, under platform control; notifications tell people what
needs their attention; settings are split cleanly into user, organisation and
platform; forms use shadcn-svelte throughout.

### Non-goals

- E-mail delivery (no SMTP in the stack yet). Invitations reach existing
  accounts in the app; new people get the link from the admin.
- Web Push through a service worker. Browser notifications only while a tab of
  the app is open.
- Self-service creation of team organisations.
- Data sharing between organisations (projects, entries stay per organisation).
- Full-text search inside documents.

## 3. Requirements

### Platform settings (P)

| ID  | Requirement                                                                                                                                                                            | Why                                       |
| --- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------- |
| P1  | Platform admins have a settings page `/admin/settings`; nobody else can read or change it.                                                                                             | platform control                          |
| P2  | A platform switch enables or disables file uploads (documents, notes, screenshots). A per-organisation override (allowed / blocked / platform default) is set by platform admins only. | storage control, the owner's request      |
| P3  | Platform admins set a maximum file size and a storage quota per organisation; uploads beyond them are refused with a message.                                                          | storage control                           |
| P4  | With uploads off, existing files stay readable, downloadable and deletable; only new uploads are refused, and the UI says why instead of showing dead buttons.                         | no data loss, no confusion                |
| P5  | Platform admins choose whether self-registration is open or invitation-only. Invitation links always allow registration.                                                               | closed instances can still grow by invite |

### Organisations and membership (O)

| ID  | Requirement                                                                                                                                                 | Why                                                      |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------- |
| O1  | An account can be a member of several organisations with a role per organisation (`orgadmin`, `member`; `solo` in the personal workspace).                  | one account for several teams                            |
| O2  | Exactly one organisation is active at a time. Everything the account sees and writes belongs to the active organisation, as before.                         | no data mixing between organisations                     |
| O3  | The user menu at the bottom of the sidebar lists the account's organisations and switches the active one.                                                   | the owner's request                                      |
| O4  | Switching is refused while the stopwatch runs or the account is clocked in, with a message saying what to stop first.                                       | a timer or attendance record belongs to one organisation |
| O5  | No data of one organisation is visible in another: entries, attendance, absences, contracts, documents, screenshots, reports, exports.                      | confidentiality                                          |
| O6  | A member can leave an organisation; an org admin can remove a member. The account and its bookings remain; the bookings stay in the organisation's reports. | bookings belong to the organisation                      |
| O7  | The last org admin of an organisation cannot leave, be demoted or be removed.                                                                               | no orphaned organisations                                |
| O8  | An account without any organisation sees a page that explains how to join one (link or invitation), not an empty app.                                       | removed members, invite-only sign-ups                    |
| O9  | After the migration every account keeps its organisation and role, and it is the active one.                                                                | no surprise for existing installations                   |

### Invitations and join links (I)

| ID  | Requirement                                                                                                                                                                    | Why                                  |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------ |
| I1  | An org admin invites a person by e-mail with a role. An existing account gets an in-app notification with accept / decline; for a new person the admin copies the invite link. | invite without handing out passwords |
| I2  | An e-mail invitation is single-use and only valid for that e-mail address.                                                                                                     | it cannot be forwarded               |
| I3  | An org admin creates join links with a role, an optional expiry and an optional use limit, copies them again later, and revokes them.                                          | onboard a whole team at once         |
| I4  | Opening a link shows the organisation and the role. Logged in: one click joins. Logged out: log in or create an account, then join.                                            | low friction                         |
| I5  | Joining makes the organisation active; the org admins are notified.                                                                                                            | the team sees who joined             |
| I6  | Expired, revoked, used-up or foreign-address links fail with a clear message; joining twice does not create a second membership.                                               | robustness                           |
| I7  | Personal workspaces cannot invite anyone.                                                                                                                                      | unchanged rule                       |

### Documents (D)

| ID  | Requirement                                                                                                                                                                                | Why                                   |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------- |
| D1  | The entry dialog has an attachments section: drop or pick files, see and remove attached files. Works for new entries too (files upload after the entry is saved).                         | the owner's request                   |
| D2  | Projects have documents of their own (contracts, specs), uploaded on the project page.                                                                                                     | project material without a fake entry |
| D3  | The documents page uploads (to a project or an entry), previews images, PDFs, Markdown and text, renames, deletes, filters by type, project and "mine", sorts, and shows the storage used. | a usable document area                |
| D4  | Members see project documents and documents on their own entries; org admins see all documents of the organisation. Changing or deleting needs the uploader or an admin.                   | follows the entry permissions         |
| D5  | Downloads cannot run scripts in the app's origin, whatever was uploaded.                                                                                                                   | uploaded HTML/SVG must not become XSS |
| D6  | Entry lists show how many attachments an entry has.                                                                                                                                        | discoverability                       |

### Notifications (N)

| ID  | Requirement                                                                                                                                                                                                                                                                                                                                                                                       | Why                            |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------ |
| N1  | The bell shows the number of unread notifications, lists the latest ones, marks them read and opens the related page. A page lists all of them.                                                                                                                                                                                                                                                   | the dead button becomes a tool |
| N2  | New notifications appear live on all open tabs and devices of the account.                                                                                                                                                                                                                                                                                                                        | timely                         |
| N3  | Notifications with real value: invitation received (accept/decline inline); member joined / invitation accepted (org admins); role changed or removed from an organisation; an admin changed or deleted one of my entries; project budget reached 80 % / 100 % (lead and org admins); stopwatch running for many hours; still clocked in from a previous day; no time booked on the last workday. | each one asks for an action    |
| N4  | Each account chooses which kinds it receives, the stopwatch threshold, and whether this browser shows desktop notifications.                                                                                                                                                                                                                                                                      | no noise                       |
| N5  | Reminders are created once per occasion, also with several app instances running.                                                                                                                                                                                                                                                                                                                 | no duplicates on multi-node    |
| N6  | Texts follow the reader's language. Old notifications are removed after 90 days.                                                                                                                                                                                                                                                                                                                  | i18n, bounded growth           |

### Settings structure and forms (S)

| ID  | Requirement                                                                                                                                                                                                                                                       | Why                     |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------- |
| S1  | Three clearly separated areas with their own sub-navigation: **my account** (profile, notifications, organisations), **organisation** (general, members & invitations, activities, work time), **platform** (overview, organisations, users, holidays, settings). | findability             |
| S2  | My account is reached from the user menu, the organisation area only by org admins (and solo users for their workspace), the platform area only by platform admins.                                                                                               | each role sees its area |
| S3  | Forms use shadcn-svelte components: Select/Combobox instead of native or hand-made dropdowns, Checkbox/Switch instead of native checkboxes, Input/Textarea, Form fields with validation messages where a schema exists.                                           | consistent, accessible  |

## 4. Acceptance

| ID  | Check                                                                      | Expected                                                                               |
| --- | -------------------------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| P1  | member and org admin open `/admin/settings` and post its action            | 403                                                                                    |
| P2  | platform admin switches uploads off; a member uploads a document           | refused; entry dialog shows the hint instead of the drop zone; existing files download |
| P3  | max size 1 MB; upload 2 MB                                                 | refused with the limit in the message                                                  |
| P5  | registration invitation-only; `/register` without and with an invite token | without: refused; with: account created and joined                                     |
| O1  | Kai is invited to a second organisation and accepts                        | Kai has two memberships, the new one active                                            |
| O3  | Kai switches back in the user menu                                         | dashboard shows the first organisation's data                                          |
| O4  | Kai starts the stopwatch and switches                                      | refused with the message                                                               |
| O5  | after switching, Kai's entries of the other organisation                   | not in the layout data, reports, exports                                               |
| O7  | the only org admin leaves / demotes themself                               | refused                                                                                |
| O8  | a member with a single membership is removed and logs in                   | "no organisation" page with the join hint                                              |
| O9  | migration on the demo database                                             | one membership per former `users.org_id`, same role                                    |
| I2  | an e-mail invitation is opened by a different account                      | refused                                                                                |
| I3  | join link with limit 1 used twice                                          | second use refused                                                                     |
| I4  | logged-out person opens a link, registers                                  | account exists, member of the organisation, lands in it                                |
| D1  | new entry with an attached file is saved                                   | the document belongs to the new entry                                                  |
| D4  | member lists documents                                                     | sees project documents and own entry documents, not other members' entry documents     |
| D5  | download an uploaded `.html` / `.svg`                                      | `Content-Disposition: attachment`, `nosniff`, sandbox CSP                              |
| N1  | Nora edits one of Kai's entries                                            | Kai's bell shows 1 unread; clicking opens `/time`                                      |
| N3  | an entry pushes a project over 80 % of its budget                          | lead and org admins get one notification, not one per entry                            |
| N5  | the reminder job runs twice for the same occasion                          | one notification                                                                       |
| S1  | org admin opens organisation settings; member opens `/settings`            | tabs General, Members, Activities, Work time; member gets 403                          |
| S3  | `grep` for native `<select>` and `type="checkbox"` outside `components/ui` | none                                                                                   |

## 5. Open questions

| Question                                                       | Effect                          | Status                                                      |
| -------------------------------------------------------------- | ------------------------------- | ----------------------------------------------------------- |
| Should uploads default to on or off on a fresh installation?   | default of P2                   | decided: on (plan E5)                                       |
| Should people be able to create team organisations themselves? | an extra entry in the user menu | open, non-goal now                                          |
| E-mail delivery for invitations and reminders                  | needs SMTP configuration        | built: [specs/027](../../../specs/027-news-by-mail/spec.md) |
