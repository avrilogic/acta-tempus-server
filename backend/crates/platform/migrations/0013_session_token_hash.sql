-- `sessions.id` held the session token itself; from now on it is the token's
-- SHA-256, the same as sessionIdOf() in src/lib/server/session-token.ts. The
-- cookies keep their tokens, so nobody is signed out. Data only, no schema
-- change. The previous release finds no session after this: while it still runs
-- beside the new one, and after a rollback, people see its sign-in page
-- (docu/auth-roles.md).
UPDATE "sessions" SET "id" = encode(sha256(convert_to("id", 'UTF8')), 'hex');
