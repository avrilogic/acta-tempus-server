-- What the program keeps for somebody whom it sends to another page, until they
-- are back with the token: a row is taken out once (docu/seats.md).
CREATE TABLE "tickets" (
	"id" text PRIMARY KEY NOT NULL,
	"purpose" text NOT NULL,
	"content" text NOT NULL,
	"expires_at" bigint NOT NULL
);
