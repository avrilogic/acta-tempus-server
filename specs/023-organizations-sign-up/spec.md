# 023: Organisations sign up themselves, with a number of seats

**Created**: 2026-12-26 | **Status**: built

## Why

An organisation could only be made by a platform admin. Whoever signed up got a workspace for
one person, on a small dark page that did not say what comes next. Nobody could set a
forgotten password without another person, and an address with a typing error became an
account that belonged to nobody.

## What people get

**US1: a team starts on its own (P1).** Somebody opens `/register`, chooses "For my team",
types the name of the organisation and sees its address at once. After the sign-up they are
its org admin and invite the others. "Just for me" makes a workspace for one person, as
before.

**US2: a second organisation (P2).** Whoever has an account makes an organisation under
_My account → Organisations_, or on the page that says they have none.

**US3: seats (P1).** The platform admin says how many people an organisation may have, for
all and as an exception for one. The members page shows how many seats are taken. When all
are, nobody can be added, and everybody who is asked to join reads why. Nobody who is in is
ever thrown out by a lower number.

**US4: the way to more seats (P1).** The operator can name an address where seats are
managed, their shop for example. The members page then has a link to it. What happens there
is not the business of this program: it knows a number, no prices, no payments.

**US5: the address is right (P1).** Where the program can send mail, a sign-up asks for a
code sent to the address. Only then the account and the organisation exist.

**US6: forgotten password (P1).** Where the program can send mail, the sign-in offers a new
password with a code sent to the address.

## Requirements

- **FR-001** A sign-up for a team makes the account, the organisation (kind `team`) with its
  first activities and the membership as `orgadmin`, or nothing of it.
- **FR-002** The address is proposed from the name (`Müller & Söhne` → `mueller-soehne`) and
  can be changed. Whether it is free is said while typing; the sign-up checks it again.
- **FR-003** Who may sign up may also make an organisation. With sign-up by invitation only,
  platform admins alone make organisations. One person makes three a day at most.
- **FR-004** Making a further organisation opens it. As with switching, it is refused while a
  timer runs or the person is clocked in.
- **FR-005** Seats: `platform_settings.orgSeats` for every team, `organizations.seats` as an
  exception for one; 0 = no limit. Without a setting there is no limit.
- **FR-006** Taken seats are the members and the open e-mail invitations. A join link takes
  none; whoever uses it does.
- **FR-007** Checked where somebody comes in: invitation, new account by an org admin, joining
  by invitation or link, sign-up with one. The check locks the organisation, so two people at
  the same moment do not share the last seat. Platform admins are not held to it.
- **FR-008** `SEATS_URL` names the address where seats are managed; `{org}` in it becomes the
  id and `{slug}` the address of the organisation. Only org admins see the link.
- **FR-008a** (added 2026-12-27) With `SEATS_KEY` that page learns who comes, by a ticket that
  is good once and for five minutes, and may read and set the number of an organisation:
  [docu/seats.md](../../docu/seats.md). It cannot lift the limit.
- **FR-009** Mail is optional: `SMTP_HOST`, `SMTP_PORT`, `SMTP_USER`, `SMTP_PASSWORD`,
  `SMTP_TLS`, `MAIL_FROM`. Without it there are no codes: a sign-up works at once, and the
  sign-in offers no new password.
- **FR-010** A code has eight digits, is valid for 30 minutes and for five tries, and only its
  hash is stored. Ten codes per address and 100 per client address a day.
- **FR-011** Asking for a new password answers the same for an address without an account. The
  new password ends all sessions.
- **FR-012** The sign-up keeps nothing until the code is right: the browser sends the form
  again together with the code.

## Decisions

- **D1 No payments here.** The program enforces a number. Who sets it, by hand or by a shop,
  is outside; so somebody who runs it for themselves has nothing of it in their way.
- **D2 The code, not a link.** A link would need the public address of the installation, which
  not every installation knows, and it opens in another browser than the one with the form.
- **D3 Sign-in with an organisation's own provider** stays with
  [specs/020](../020-organization-sign-in/spec.md).

## Not part of it

- Sending invitations by mail; the link is still handed over by a person.
- Confirming the addresses of accounts that exist already.
