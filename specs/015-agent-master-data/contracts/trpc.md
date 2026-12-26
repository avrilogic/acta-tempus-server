# tRPC contract changes (specs/015)

## `apiKeys` (changed)

- `options` → each organisation also has `unlimitedAllowed` (personal) and
  `masterdataAllowed` (the person has the three manage abilities there).
- `create` / `update`: `writeWindowDays: number | null` (null = unbegrenzt,
  only where `unlimitedAllowed`); `scopes` may contain `masterdata` (only where
  `masterdataAllowed`, else 403).
- `list` → `writeWindowDays` and `effectiveWindowDays` are `number | null`.

## `masterData` (new)

| Procedure | Input                                                   | Output / rules                                                                                                                                                        |
| --------- | ------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `history` | `{ entity: 'customer' \| 'project' \| 'activity', id }` | Rows newest first: `seq, operationId, kind, at, via, keyName, actorName, revertOf, before, after, revertible`. Any member of the row's organisation (the active one). |
| `revert`  | `{ operationId }`                                       | Takes back an agent operation (R4, R5). Needs the manage ability of every row's kind in the active organisation; refusals as `error(409, message)`.                   |
