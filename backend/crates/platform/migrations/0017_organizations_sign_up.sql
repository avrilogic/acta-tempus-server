-- specs/023. The number of people an organisation may have when it differs from
-- the platform's; 0 = unlimited, empty = the platform's number.
ALTER TABLE "organizations" ADD COLUMN "seats" integer;--> statement-breakpoint
-- Codes sent by mail: for a sign-up and for a new password. Only their hashes.
CREATE TABLE "mail_codes" (
	"purpose" text NOT NULL,
	"email" text NOT NULL,
	"code_hash" text NOT NULL,
	"tries" integer DEFAULT 0 NOT NULL,
	"expires_at" bigint NOT NULL,
	CONSTRAINT "mail_codes_purpose_email_pk" PRIMARY KEY("purpose","email")
);
