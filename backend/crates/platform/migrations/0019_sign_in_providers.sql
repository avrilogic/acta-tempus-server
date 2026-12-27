-- specs/020, steps 2 and 3: signing in with an OpenID Connect provider.
CREATE TABLE "org_providers" (
	"org_id" text PRIMARY KEY NOT NULL REFERENCES "organizations"("id") ON DELETE cascade,
	"label" text NOT NULL,
	"issuer" text NOT NULL,
	"client_id" text NOT NULL,
	"client_secret" text NOT NULL,
	"tested_at" bigint,
	"enabled" boolean DEFAULT false NOT NULL,
	"required" boolean DEFAULT false NOT NULL,
	"updated_by" text REFERENCES "users"("id") ON DELETE set null,
	"updated_at" bigint NOT NULL
);--> statement-breakpoint
-- Who is who at a provider; without an organisation it is that of the installation.
CREATE TABLE "identities" (
	"id" text PRIMARY KEY NOT NULL,
	"org_id" text REFERENCES "organizations"("id") ON DELETE cascade,
	"issuer" text NOT NULL,
	"subject" text NOT NULL,
	"user_id" text NOT NULL REFERENCES "users"("id") ON DELETE cascade,
	"created_at" bigint NOT NULL
);--> statement-breakpoint
CREATE UNIQUE INDEX "identities_person_idx" ON "identities" ((coalesce("org_id", '')), "issuer", "subject");--> statement-breakpoint
CREATE INDEX "identities_user_idx" ON "identities" ("user_id");--> statement-breakpoint
-- Opened by the provider of this organisation: the session opens nothing else.
ALTER TABLE "sessions" ADD COLUMN "scope_org_id" text REFERENCES "organizations"("id") ON DELETE cascade;--> statement-breakpoint
-- Which providers a session of the whole account has been to as well.
CREATE TABLE "session_proofs" (
	"session_id" text NOT NULL REFERENCES "sessions"("id") ON DELETE cascade,
	"org_id" text NOT NULL REFERENCES "organizations"("id") ON DELETE cascade,
	"until" bigint NOT NULL,
	CONSTRAINT "session_proofs_pk" PRIMARY KEY("session_id","org_id")
);
