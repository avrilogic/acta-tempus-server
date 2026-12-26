# Feature Specification: Lock and unlock accounts

**Feature Branch**: `017-lock-accounts` (work happens on a worktree branch; the name labels the folder)

**Created**: 2026-12-24

**Status**: Built 2026-12-24

**Input**: Lock and unlock accounts. With an identity provider in front of
several services, each of them must be able to lock an account at once.

## Context

A platform admin could only delete an account, and deleting is refused as soon
as the account has bookings (constitution III). So there was no way to keep
somebody out whose time entries must stay.

## User Scenarios & Testing _(mandatory)_

### User Story 1 - Lock an account (Priority: P1)

A platform admin locks a person on `/admin/users`. The person is out at once:
open pages go to the sign-in page, the cookie is refused, API keys answer 401.
Nobody can sign in to the account.

**Independent Test**: `e2e/account-lock.spec.ts`, first test.

**Acceptance Scenarios**:

1. **Given** a person with an open page and an API key, **When** the account is
   locked, **Then** the page goes to `/login`, the cookie and the key get 401.
2. **Given** a locked account, **When** somebody enters a wrong password,
   **Then** the answer is the usual "Ungültige Anmeldedaten."; **When** the
   password is right, **Then** the page says that the account is locked.
3. **Given** a running timer or an open clock-in, **When** the admin opens the
   lock dialog, **Then** it says that one is running and goes on.
4. **Given** a sign-in at the same moment as the lock, **Then** no session is
   left, not even after unlocking.

### User Story 2 - Unlock it (Priority: P1)

The admin unlocks the account. The person signs in again and finds everything
as it was; the API keys work again. Old sessions stay ended.

## Requirements _(mandatory)_

- **FR-001**: Only platform admins lock and unlock.
- **FR-002**: Nobody locks their own account. One platform admin who is not
  locked always stays: the last one can neither be locked, nor lose the role,
  nor be deleted; locked admins do not count.
- **FR-003**: Locking ends all sessions of the person in the same transaction
  and the live streams with them.
- **FR-004**: While locked: no sign-in, no session, no API key.
- **FR-005**: Nothing is deleted, revoked or stopped: entries, memberships,
  keys, a running timer and an open clock-in stay.
- **FR-006**: That an account is locked is said only after the right password.
  Other members of the organisation are not told.

## Clarifications

### Session 2026-12-24

- Running timer and open clock-in: the lock leaves them alone and the dialog
  says so. The app records working time; stopping or booking something for
  somebody else would be a change to it (default chosen while building).

## Out of scope

- An API for the identity provider; it comes with that project.
- Locking by org admins; they remove the membership.
