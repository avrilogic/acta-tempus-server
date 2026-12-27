# 024: Programs sign in through the browser

**Created**: 2026-12-27 | **Status**: built

## Why

To connect Claude or ActaTempus Desktop somebody had to make an API key, copy it, and put it
into a file or a command. Most people know neither. Other services show how it goes: the
program opens the browser, the person says yes, done.

## What people get

**US1: connect with one address (P1).** Somebody enters `https://<host>/mcp` in Claude. The
browser opens ActaTempus, they sign in if they are not, see what the program asks for and
click "Allow". The program works.

**US2: ActaTempus Desktop (P1).** The program knows the address already. A click on "Sign in"
opens the same page and leads back to the program.

**US3: several devices (P1).** Every connection has a name, which the person can change when
they allow it: "Claude laptop", "Claude office". The profile lists them, and each can be
changed or disconnected on its own.

**US4: keys stay (P2).** Scripts and programs without this sign-in still take a key made by
hand. It is on the same page, folded away.

## Requirements

- **FR-001** What a program gets is an API key like any other (`api_keys`), so rights, write
  window, history, undo and revoking hold for it. The row remembers where the program is
  (`program`: the host of its web site, empty on the own computer).
- **FR-002** OAuth 2.1 with PKCE (`S256` only), for public clients. A program finds the rest
  from the `401` of `/mcp`: `/.well-known/oauth-protected-resource/mcp` (RFC 9728) names the
  authorization server, `/.well-known/oauth-authorization-server` (RFC 8414) its addresses.
- **FR-003** Any program may introduce itself (`POST /oauth/register`, RFC 7591). Nothing is
  stored: the `client_id` holds the name and the addresses it gave. It proves nothing.
- **FR-004** So the page says where the program leads back to, besides the name it chose for
  itself, and that one should only allow what one has just started. Addresses: `https`, `http`
  on the own computer with any port, and the schemes of a few editors. A request whose address
  is not one of the introduced ones leads nobody anywhere.
- **FR-005** The page offers the rights the program asks for. On from the start: read, describe,
  book; "clock in and out" only for ActaTempus Desktop; "read from your computer" (specs/025)
  and "master data" never, and the latter is only offered where the person may do it by hand.
  The write window is the organisation's, 90 days in a personal one.
- **FR-006** The code is good once and for five minutes; the key is made when it is fetched.
- **FR-007** A connection ends when it has not been used for 90 days. There are no refresh
  tokens: with each use the end moves on.
- **FR-008** `POST /oauth/revoke` (RFC 7009) lets a program end its own connection. A key made
  by hand is left alone.
- **FR-009** Only organisations with agent access are offered; without one the page says who can
  switch it on. While `/mcp` is off for the installation, none of these addresses exist.
- **FR-010** Nothing here looks at the cookie except the page, whose two calls go through the
  API like every other. The page cannot be framed.
- **FR-011** `IMPRINT_URL` and `PRIVACY_URL`: links to the operator's pages before the sign-in
  and in the user menu.

## Decisions

- **The access token is the key itself**, not a short-lived token beside it. Every call looks
  the key up anyway, so "disconnect" works at once, and there is nothing to refresh, to rotate
  or to lose between two processes.
- **No client metadata documents** (the successor of registering): the server would have to
  fetch addresses that strangers name. Claude and ChatGPT both register when it is not offered.

## Where

`rules/src/agent/program.rs` (where a program may lead back to), `agents/src/programs.rs` (the
sign-in), `mcp/src/sign_in.rs` (its addresses), `webui/src/routes/(app)/allow`. Tests:
`mcp/tests/sign_in.rs`, `webui/e2e/programs.spec.ts`.
