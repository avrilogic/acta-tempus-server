# 027: News by mail

**Created**: 2026-12-29 | **Status**: built

## Why

News stood at the bell only. Whoever does not open ActaTempus every day learned too late that
somebody waits for a decision about leave, or that the timer runs since yesterday. And nobody was
told when the password of their account changed. Mails existed for codes only, as plain text.

## What people get

**US1: what matters by mail (P1).** Somebody asks for leave. The approver gets a mail at once, with
a button that leads there. That a colleague joined can wait: it comes with everything else, once a
day.

**US2: everybody chooses (P1).** Under _Benachrichtigungen_ one choice for everything (what matters
at once, everything at once, my own), and for each kind when its mail comes: at once, once a day,
never. Independent of that, whether it stands in the app.

**US3: the account is guarded (P1).** A new password, a new way to sign in or a new access of a
program is told to the owner by mail, at once and always, with what to do if it was not them.

**US4: mails that can be read (P2).** They look like the app, in light and dark, and say the same as
plain text. They are in the language of the account.

## Requirements

- **FR-001** Everything that stands at the bell can also come by mail. The kinds are those of the
  settings page, and invitations and reports, which are always in the app.
- **FR-002** Without a choice, a mail comes at once for invitations, leave, reports, a timer that
  runs too long and a forgotten clock-out. Team, changed entries, budgets and missing bookings come
  once a day.
- **FR-003** What guards the account and the notice that leave can forfeit (specs/010 D13) come at
  once, whatever is chosen, and are always in the app.
- **FR-004** News goes only to an address that is known to belong to the person: confirmed with a
  code at the sign-up, for a new password or on the settings page, or by the provider of the
  installation. Accounts from before confirm theirs once.
- **FR-005** The mail of the day comes at ten in the time zone of the server, with what was not read
  meanwhile. If there is nothing, no mail comes.
- **FR-006** One account gets at most 30 mails at once a day; the rest waits for the mail of the day.
- **FR-007** A mail goes out once, also with several replicas, and is tried again for three days if
  the mail server is away. A code is sent at once and is never stored.
- **FR-008** Without a mail server nothing changes, and the settings page does not speak of mails.
- **FR-009** A client from before keeps what was chosen about mails.

## Decisions

- **No mail to an address that nobody confirmed.** An org admin enters addresses, and an
  installation can be open to everybody. Otherwise a stranger's text would reach any mailbox in the
  name of ActaTempus.
- **Invitations by link stay as they are** (specs/023): who has no account yet gets no mail from
  here, for the same reason.
- **The address stays one per account.** Another one to choose from can come when an account can
  have several.
- **PostgreSQL and SQLite need nothing else**: the mails wait in a table, there is no queue beside
  the database.
