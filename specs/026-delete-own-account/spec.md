# 026: People delete their account themselves

**Created**: 2026-12-27 | **Status**: built

## Why

Whoever signs up themselves must be able to leave the same way. Until now only a platform
admin could delete an account, and not even they could once it had bookings.

## What people get

**US1: gone with one step (P1).** Somebody tried ActaTempus for themselves. Under _Mein Konto_
they delete the account, see before what goes with it, type their password, and nothing of
theirs is left.

**US2: the employer keeps its records (P1).** Somebody leaves a company and deletes their
account. The hours they recorded there belong to the company, which has to keep them. They stay
in its reports under the person's name. Everything else goes, and the address is free again.

**US3: nobody is left outside (P1).** The only admin of a team with other people is told to
name another one first.

## Requirements

- **FR-001** _Mein Konto_ offers "Konto löschen". Before the password is asked, it lists by name
  which organisations are deleted, which keep something, and what stands in the way.
- **FR-002** Deleted with everything in them, files included: the personal workspace, and every
  team whose org admin is the person and that has no other member.
- **FR-003** A team with other members and no other org admin blocks the deletion. So do the last
  platform admin, and a timer or a clock-in that still runs in an organisation that stays.
- **FR-004** An organisation that stays keeps what was recorded in it: bookings, attendance,
  leave, contracts, documents, screenshots. Its org admins are told, as when somebody leaves.
- **FR-005** If an organisation keeps something, the account is closed: name, initials and colour
  stay for its reports. Address, user name, password, job title, settings, sessions, keys, ways
  to sign in, notifications and the platform right are gone. Nobody can open it again, not even
  a platform admin, and their lists no longer show it.
- **FR-006** If no organisation keeps anything, the row itself is deleted. A closed account goes
  with the last organisation that kept something of it.
- **FR-007** It takes the password. An account without one must have signed in within the last 15
  minutes. A session that opens one organisation only cannot do it.
- **FR-008** The call names the organisations that the person saw as deleted. If they are others by
  now, nothing happens and the person looks again.
- **FR-009** The address and the user name can be used for a new account at once.

## Decisions

- **At once, no waiting time.** The list and the password are the safeguard. Backups of the
  operator keep the data until they are replaced, which their privacy statement says.
- **Closed instead of anonymous.** A company must know whose hours it keeps. When it no longer
  needs them it is up to the company, which deletes them.
- **A column `closed_at`** beside `disabled_at`: a closed account is locked for good, and the
  locks that exist already stop its sessions and keys.
- **No export here.** The reports export already, and the page links there.
