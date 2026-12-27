# 020: Organisation addresses and signing in with the organisation's own provider

**Created**: 2026-12-26 | **Status**: step 1 (doors) live since 2026-12-26, steps 2 and 3 (providers) built 2026-12-27

## Why

An organisation wants its people to sign in with the account they already have
(Microsoft Entra, Google Workspace, Keycloak, idp), and an address of its own.
At the same time one person works for several organisations and wants to look into
each of them without changing the address.

## In one paragraph

There is one app at one address, `app.<host>`, and one account per person, as
today. `<slug>.<host>` is only a **door**: it leads to the sign-in of that
organisation and from there into `app.<host>` with that organisation active. So
there is one cookie and one return address for all providers, and changing the
organisation stays a click in the menu. What a sign-in opens depends on the way it
was made: an organisation's provider opens that organisation and no other.

## What people get

**US1: an address per organisation (P1).** `https://nordlicht.<host>/attendance` leads
to the working time of Nordlicht in the app. Who is not signed in sees the name and
the logo of the organisation above the sign-in.

**US2: signing in with the organisation's provider (P1).** An org admin enters the
provider's address, client id and secret under _Einstellungen_, tries it, and
switches it on. The sign-in of that organisation then has a button for it. Who
comes for the first time gets an account and a membership as `member`.

**US3: several organisations, one address (P1).** Somebody with memberships in three
organisations switches between them in the menu. If one of them requires its
provider and it was not used in this session, the switch goes there first;
somebody who is still signed in there notices only a short flicker.

**US4: the organisation requires its provider (P2).** Its org admin says that the
organisation opens only this way. A way in for emergencies stays: the superadmin
can switch the requirement off.

**US5: a provider of the installation (P1).** The operator names one provider for
everybody (`OIDC_ISSUER`). It is on the sign-in and the sign-up and opens the whole
account, because the operator could do that anyway.

## Requirements

- **FR-001** The door is a path of the app, `/enter/<slug>?to=<path>`. On a site host
  (`SITE_HOSTS`, [docker.md](../../docu/docker.md#one-domain-for-the-app-and-the-organisations)) `<slug>.<host>/<path>` leads there. An installation with one
  address has the same without wildcard DNS or certificate.
- **FR-002** Whoever knows the address of a team sees its name and its logo before the
  sign-in (US1). A personal space, whose name is that of a person, looks like an address
  that nobody has. Nothing lists the organisations.
- **FR-003** `app`, `www`, `api`, `mail` and the like are not given as slugs
  (`rules/src/address.rs`). Slugs are `[a-z0-9-]` without a dash at an end, which all
  existing ones are.
- **FR-003a** A member goes through the door without a page in between, and the
  organisation is the active one afterwards. While a clock runs elsewhere, the door says so
  and changes nothing, like the switch in the menu.
- **FR-004** A person is issuer and subject, never the e-mail address. The same address
  never takes over an account: whoever has one signs in and links (rules of
  `idp-kit`, `docu/use.md`).
- **FR-005** The session remembers which ways it was opened: the person's own password,
  the provider of organisation A, that of B. An organisation can be entered with

  | Organisation          | own password | its own provider | another organisation's provider |
  | --------------------- | ------------ | ---------------- | ------------------------------- |
  | without a provider    | yes          | –                | no                              |
  | with a provider       | yes          | yes              | no                              |
  | requires its provider | no           | yes              | no                              |
  | personal space        | yes          | –                | no                              |

- **FR-006** An open way through a provider lasts 12 hours, then the provider is asked
  again. Whoever was removed there is out after that time at the latest.
- **FR-007** The client secret is sealed with a key from the configuration
  (`SECRET_KEY`), never returned, and never in an export or a log. Without the key the
  feature is off.
- **FR-008** The provider's address is `https`. An address inside the own network is
  refused: an org admin must not be able to make the server ask internal services. That of
  the installation may be there. Every organisation has a return address of its own: with one
  for all, a provider could send people on to another one and be told the code for their
  account there (RFC 9700, 4.4).
- **FR-009** Setting up, changing and requiring a provider needs the password again, or a
  fresh sign-in of an account that has none, and is recorded in the log.
- **FR-009a** A provider is switched on only after somebody has come back from it with the same
  settings, and required only from a session that has been there: a wrong setting must not
  lock an organisation out.
- **FR-010** API keys go on as long as the membership does. An org admin sees them and can
  end them, as today. A session of the provider makes keys for its own organisation only.
- **FR-011** Whoever was removed from an organisation or left it does not come back through its
  provider; that needs an invitation, and they accept it themselves. Coming for the first time takes a seat
  ([specs/023](../023-organizations-sign-up/spec.md)) and tells the org admins.
- **FR-011a** A session of the provider gets nothing that reaches further: it sets no password of
  others, makes nobody an org admin and changes what the whole account has (name, language,
  notifications) only while the account belongs to no other organisation. It ends when the
  provider is switched off, changed or removed.
- **FR-012** The own timer and notifications belong to the person: they stay in reach while the
  active organisation is closed. Everything else of it answers as if there were none.

## Decisions

- **D1 A door and not a whole app per address.** With the app under every
  `<slug>.<host>`, each has a cookie of its own: whoever switches signs in again, or
  there is one cookie for all subdomains, which then goes to everything
  else that ever runs below the domain. Every provider would need every
  address as return address. It would buy nothing but the slug in the address bar.
- **D2 A provider opens only its own organisation.** Its administrators can sign in as
  any of their people. If that opened the whole account, they could read the times of
  other organisations and the personal space. This is the point where a simple
  solution would be wrong.
- **D3 OpenID Connect with `idp-kit`, no SAML.** Entra, Google, Okta, Keycloak and
  idp all speak it. SAML is a protocol of its own with a long history of holes in the
  checking of signed XML; whoever has only that puts a broker such as Keycloak in
  between.
- **D4 Accounts stay with the platform, not with the organisation.** Two accounts for one
  person would lose the switching (US3).

## In this order

1. **Doors** (small): `/enter/<slug>`, the address, name and logo, active organisation.
   Useful without any provider.
2. **Providers** (medium): settings, sealing, sign-in, linking, first membership, and
   the ways of a session (FR-005) from the beginning, because they cannot be added
   later without signing everybody out.
3. **Requiring** (small, after 2).

A version from before step 2 does not know `sessions.scope_org_id` and would take such a
session for one of the whole account. Whoever goes back to one deletes them first:
`delete from sessions where scope_org_id is not null`.

## Not part of it

People and groups sent by the provider (SCIM), roles from the provider, domains of
one's own per organisation, recognising the organisation by the e-mail domain (needs a
proof that the domain belongs to it; can come later in front of the same doors).
