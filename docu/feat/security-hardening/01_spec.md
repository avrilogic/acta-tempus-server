# Security hardening — Spec

Status: implemented · Last updated: 2026-10-03

What must hold, not how it is built.

---

## 1. Problem

The audit on 2026-10-03 found measurable credential and tenant gaps:

- `select()` on `users` sends `password_hash` to the browser in layout and admin payloads.
- Uploaded files lie outside the Docker volume → gone after a redeploy.
- Org admins load time entries without an SQL organisation filter (cross-tenant data in the process).
- Screenshot and document access checks organisation and ability insufficiently.
- Entry create/delete do not check the defined abilities.
- An empty production database seeds known demo passwords.

## 2. Goal

No secret and no row or file of another tenant reaches the client without the
matching ability and organisation membership; uploads survive redeploys;
production does not seed automatically.

### Non-goals

- Password reset / invite flow
- Distributed rate limiting (Redis or similar)
- Virus scan for uploads
- Full REST API deprecation (only the same checks)

## 3. Requirements

| ID  | Requirement                                                                                                                                                             | Why                           |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------- |
| A1  | Responses with user lists never contain `passwordHash` / `password_hash`.                                                                                               | close the credential leak     |
| A2  | Uploaded files (documents, screenshots, logos) live under the persistent data directory and survive a container restart.                                                | avoid data loss               |
| A3  | Time entries for an organisation are loaded only if the project belongs to the user's organisation (SQL, not just a JS filter).                                         | tenant isolation              |
| A4  | Reading/deleting a screenshot only for the owner or users with `entries:read:all` / the matching delete ability **and** the same `orgId`.                               | close the IDOR                |
| A5  | Documents: list/read only within the own organisation; write/delete only owner or `entries:edit:any`; upload max. 10 MB.                                                | ownership + DoS               |
| A6  | Creating an entry requires `entries:create`; deleting requires `entries:delete:own` (owner) or `entries:delete:any`; changing the project only within the organisation. | enforce the ability model     |
| A7  | The automatic demo seed does not run with `NODE_ENV=production` unless `ALLOW_DEMO_SEED=1`.                                                                             | no known production passwords |
| A8  | Logo upload does not accept SVG.                                                                                                                                        | XSS risk                      |

## 4. Acceptance

| ID  | Check                                                                   | Expected                          |
| --- | ----------------------------------------------------------------------- | --------------------------------- |
| A1  | after login, inspect the network payload of `/` and `/admin/users`      | no `passwordHash`/`password_hash` |
| A2  | upload a file, restart the container, fetch the file again              | 200, same content                 |
| A3  | two organisations with entries; load as org admin of A                  | only entries of A's projects      |
| A4  | GET another organisation's screenshot by ID                             | 403/404                           |
| A5  | another organisation's document; upload > 10 MB                         | 403 or 400                        |
| A6  | member without create ability (simulated) / delete someone else's entry | 403                               |
| A7  | empty database with `NODE_ENV=production` without the flag              | no seed                           |
| A8  | POST a logo as `image/svg+xml`                                          | 400                               |

## 5. Open questions

| Question | Effect | Status        |
| -------- | ------ | ------------- |
| —        | —      | none blocking |
