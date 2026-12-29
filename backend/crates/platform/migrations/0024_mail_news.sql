-- specs/027: news also by mail. An address gets mail once its owner has shown that it
-- is theirs, with a code.
ALTER TABLE "users" ADD COLUMN "email_confirmed_at" bigint;
-- News that somebody wants by mail only is not in the list. Its mail: "atOnce", "daily"
-- until the mail of the day tells it, "told" after that, or none.
ALTER TABLE "notifications" ADD COLUMN "listed" boolean DEFAULT true NOT NULL;
ALTER TABLE "notifications" ADD COLUMN "mail" text;
CREATE INDEX "notifications_daily_idx" ON "notifications" ("created_at") WHERE "mail" = 'daily';
-- Mails until the mail server has taken them. The address is looked up when one goes out.
CREATE TABLE "mails" (
	"id" text PRIMARY KEY NOT NULL,
	"user_id" text NOT NULL REFERENCES "users"("id") ON DELETE CASCADE,
	"letter" jsonb NOT NULL,
	"tries" integer DEFAULT 0 NOT NULL,
	"next_at" bigint NOT NULL,
	"expires_at" bigint NOT NULL
);
CREATE INDEX "mails_next_idx" ON "mails" ("next_at");
CREATE INDEX "mails_user_idx" ON "mails" ("user_id");
