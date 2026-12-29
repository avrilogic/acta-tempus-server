# Mail

With a mail server ([settings](docker.md#mail-and-seats)) ActaTempus sends codes, and news to
whoever wants it by mail ([specs/027](../specs/027-news-by-mail/spec.md)). Without one everything
stands in the list at the bell only, and nothing about mails is offered.

```mermaid
flowchart LR
  something[Something happens] --> notify["notify()"]
  notify -->|in the app| list[(notifications)]
  notify -->|at once| mails[(mails)]
  notify -->|daily| list
  list -->|at ten| mails
  mails --> outbox[outbox.rs] --> server[Mail server]
  code[A code] --> server
```

## Who gets what

`notify()` in `platform/src/notifications.rs` is the only way to tell somebody something. It
asks what each recipient chose (`users.notification_prefs`) and writes the row for the list and
the mail in one transaction.

- **Kinds:** `NotificationPref` in `rules/src/notifications.rs`, one or more types each. There
  stands when a mail comes for whoever chose nothing (`quiet`), and what nobody can switch off
  (`always`): what guards the account, and the notice that leave can forfeit.
- **Only to an address that is known to be theirs.** An org admin can enter any address for a new
  account. `users.email_confirmed_at` is set by the code of a sign-up, of a forgotten password or
  of the page _Benachrichtigungen_, and by the provider of the installation. Nothing goes to an
  account that is locked or closed.
- **At most 30 mails at once a day** to one account; what comes after that waits for the mail of
  the day.
- **The mail of the day** (`daily_mail.rs`) goes out at ten in the time zone of the server, with
  what came since the last one and was not read yet. If there is nothing, none comes.

A new kind of news: a type in `rules/src/notifications.rs` with its kind, its texts in
`rules/src/i18n.rs`, and the same in `webui/src/lib/notifications.ts` and `lib/i18n/messages/`.

## How they go out

`outbox.rs` sends what is in `mails`. Every replica does: whoever takes a mail has it for a
minute, and if that replica is gone, another one goes on. A mail that the server does not take is
tried again after 1, 2, 4 … 60 minutes, for three days. One that is sent twice because a replica
died in between has the same `Message-ID`, so mail programs show it once. When the program stops,
it ends the mail it is at.

Codes do not wait there: `accounts/src/mail_codes.rs` sends them while the person waits, and only
their hash is stored.

## How a mail looks

`rules/src/paper.rs` writes one description twice, as text and as HTML. The HTML is in
`paper/paper.html`: tables and a colour at every element, for mail programs. Nothing in it comes
from anywhere else, so opening a mail tells nobody. `paper/colours.json` has the colours of the
web app, light and dark; a test checks that they can be read.

What people wrote is always escaped, and only pages of this installation become links: they
begin with `ORIGIN`. Without it a mail has no links.

To look at mails during development, start a mail catcher and point the program at it:

```sh
docker run --rm -p 1025:1025 -p 8025:8025 axllent/mailpit
SMTP_HOST=localhost SMTP_PORT=1025 SMTP_TLS=off MAIL_FROM="ActaTempus <no-reply@example.org>" make run
```
