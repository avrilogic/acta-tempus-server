# Signing in with a provider

People can sign in with an account they already have somewhere else, at any service that
speaks OpenID Connect. There are two kinds, and they open different things:

|             | of the installation                                       | of an organisation                                            |
| ----------- | --------------------------------------------------------- | ------------------------------------------------------------- |
| set up by   | the operator, with settings of the program                | an org admin, under _Einstellungen → Anmeldung_               |
| button      | on `/login`, `/register` and the organisations' addresses | at the address of the organisation                            |
| opens       | the whole account                                         | that organisation and nothing else of the person              |
| first visit | connects an account, or creates one                       | the same, and the person becomes a member of the organisation |

The reasons are in [specs/020](../specs/020-organization-sign-in/spec.md).

## For the operator

| Variable                               |                                                                                                                                                                         |
| -------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `ORIGIN`                               | required for both. Return address to register at the installation's provider: `<ORIGIN>/api/auth/callback`                                                              |
| `SECRET_KEY`                           | seals the secrets of the organisations' providers, at least 32 characters, e.g. from `openssl rand -base64 32`. Without it organisations have no providers of their own |
| `OIDC_ISSUER`                          | address of the installation's provider, e.g. `https://id.example.com`; none without it                                                                                  |
| `OIDC_CLIENT_ID`, `OIDC_CLIENT_SECRET` | this program at that provider                                                                                                                                           |
| `OIDC_LABEL`                           | its name on the button; by default its host                                                                                                                             |

Keep `SECRET_KEY` with the backup. With another one the stored secrets do not open: the log
says so, and each organisation has to enter its secret again.

The installation's provider may be in the own network. One of an organisation must be reachable
on the internet over `https`, because otherwise an org admin could make the server ask internal
services.

`ORIGIN` is one address, so `TRUSTED_ORIGINS` is needed for every other one the app is used at.

**When nobody gets in any more.** An organisation can require its provider. If that one is gone,
a platform admin lifts the requirement on `/admin/organizations/<id>`; passwords work again then.

## For an org admin

1. Create an application (a "web application" with a client secret) at your provider and enter
   the return address that _Einstellungen → Anmeldung_ shows. Every organisation has its own.
2. Enter the name for the button, the address of the provider (issuer), client id and secret,
   and confirm with your password.
3. **Ausprobieren.** You sign in there and come back. Until then the switches stay locked.
4. **Anmeldung über den Dienst erlauben.** Whoever may use the application at your provider can
   come in from now on, and takes a seat. So let only the right people use it there.
5. **Nur noch über den Dienst**, if you want: a password does not open the organisation any more.
   You can only switch it on in a session that has been at the provider.

| Provider           | Issuer                                               | Create the application under                         |
| ------------------ | ---------------------------------------------------- | ---------------------------------------------------- |
| Microsoft Entra ID | `https://login.microsoftonline.com/<tenant id>/v2.0` | App registrations → New registration, platform "Web" |
| Google Workspace   | `https://accounts.google.com`                        | Google Cloud → OAuth client, audience "Internal"     |
| Keycloak           | `https://<host>/realms/<realm>`                      | Clients → OpenID Connect, client authentication on   |

With Google the audience must be "Internal", with Entra "this organizational directory only":
otherwise every Google or Microsoft account can come in.

## What happens to accounts

- A person is recognised by what the provider calls them for good (`sub`), never by the e-mail
  address. Who comes for the first time and has an account connects it with their password.
- An account created this way has no password. Its owner can set one under _Mein Konto_, right
  after signing in.
- After 12 hours in an organisation's provider's session it is asked again. Whoever was removed
  there is out by then.
- Whoever left the organisation in ActaTempus or was removed stays out: their account at the
  provider does not bring them back in without a new invitation, which they accept themselves.
- A session of an organisation's provider cannot set the password of others or make org admins,
  and it changes the own profile only while the account belongs to no other organisation. For
  that, sign in with the password or the installation's provider.
- An org admin cannot set the password of somebody who is connected with the installation's
  provider: they would not notice.
- Switching the provider off, changing or removing it ends every session it has opened.
- API keys are not touched. They end with the membership.
