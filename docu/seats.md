# A page of your own for seats

How many people an organisation can have is a number: that of the platform, or one of its
own ([docker.md](docker.md#mail-and-seats)). Whoever gives out seats somewhere else, by an
order, a contract or a form, can connect that page: an org admin gets there with one click,
and the page sets the number. ActaTempus does not know why the number is what it is.

## Settings

| Variable    |                                                                                                                                   |
| ----------- | --------------------------------------------------------------------------------------------------------------------------------- |
| `SEATS_URL` | the page; `{org}` becomes the id and `{slug}` the address of the organisation. Alone it is a link and nothing more                |
| `SEATS_KEY` | a secret that both sides know, at least 32 characters, e.g. from `openssl rand -base64 32`. Without it the calls below answer 503 |

## The way there

1. On _Einstellungen → Mitarbeiter_ an org admin follows „Plätze verwalten“, which is
   `GET /api/seats/open`.
2. ActaTempus sends the browser to `SEATS_URL` with `ticket=…` added.
3. The page redeems the ticket from its server. It is good for five minutes and one call.
   After that the page keeps a session of its own.

The address never says who comes; the answer to the ticket does.

## Calls

With `Authorization: Bearer <SEATS_KEY>`, from server to server, JSON. A wrong key gets 401.
Errors are `{"message": "…"}`.

| Call                                            | Answer                                                         |
| ----------------------------------------------- | -------------------------------------------------------------- |
| `POST /api/seats/ticket` with `{"ticket": "…"}` | the organisation and the person; 404: unknown, too old or used |
| `GET /api/seats/orgs/{id}`                      | the organisation; 404: there is no such team (any more)        |
| `PUT /api/seats/orgs/{id}` with `{"seats": 12}` | the organisation as it is now                                  |

`seats` is the whole number, those of the platform included: 1 to 100000, or `null` for the
number of the platform. To lift the limit is left to a platform admin. The call sets and
does not add, so it can be repeated. Fewer seats than people is allowed: nobody has to go,
but nobody else can come.

A team can be gone from one day to the next: whoever is alone in it may delete their account
and the team with it. So ask for every organisation that has an order from time to time, and
end the order at a 404.

```json
{
  "org": {
    "id": "org_…",
    "name": "Nordlicht Studio",
    "slug": "nordlicht-studio",
    "seats": 12,
    "limit": 12,
    "included": 5,
    "taken": 7
  },
  "person": {
    "id": "user_…",
    "name": "Ada Beispiel",
    "email": "ada@example.org",
    "locale": "de"
  },
  "backUrl": "https://app.example.org/settings/users"
}
```

- `seats`: the number of its own, `null` if it has none
- `limit`: the number that counts, `null` = unlimited
- `included`: the number of the platform, `null` = unlimited
- `taken`: members and open e-mail invitations
- `person`, `backUrl`: only in the answer to a ticket. `locale` is `null` if the person has
  chosen none, `backUrl` if `ORIGIN` is not set
