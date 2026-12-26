# Implementation Plan: Lock and unlock accounts

**Date**: 2026-12-24 | **Spec**: [spec.md](spec.md)

## Summary

1. **Data**: `users.disabled_at` (epoch ms, null = open), migration
   `0014_account_disabled`. Expand only; the previous release ignores it.
2. **Rules** in `src/lib/server/account-lock.ts`: `lockAccount`,
   `unlockAccount`, `anotherSuperadmin` (also used by the platform role).
3. **Gates**: `createSession` (returns null), `validateSession`,
   `loadPrincipal`.
4. **UI**: button and badge on `/admin/users`, dialog with the hint about a
   running timer or clock-in.

## Decisions

- **R1 The race with a sign-in.** Checking a password takes long enough to be
  overtaken by a lock. `createSession` reads the account `FOR SHARE` in the
  transaction of the insert, `lockAccount` updates the account before it
  deletes the sessions. Whoever comes second sees the other: the sign-in finds
  the lock, or its session is deleted.
- **R2 Sessions are deleted, not only refused.** Otherwise a stolen cookie
  would work again after unlocking.
- **R3 Keys are refused, not revoked.** A key is set up on the person's
  machines; unlocking should bring back what was there.
- **R4 Not in `publicUserColumns`.** These columns reach every member of the
  organisation; only `/admin/users` loads `disabledAt`.

## Constitution Check

- I nothing in memory; the event `session` reaches the streams of all pods.
- II form actions under `/admin`, covered by `WRITE_GUARDS`.
- III bookings untouched, tested.
- V `e2e/account-lock.spec.ts`.
- VI German texts through `i18n`, `/admin/users` as before.
