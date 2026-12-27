-- specs/026: an account that its owner has deleted while an organisation keeps what was
-- recorded in it. Only the name is left of it, for the reports; nobody opens it again.
ALTER TABLE "users" ADD COLUMN "closed_at" bigint;
