-- specs/020 FR-011: whoever left an organisation or was removed comes back with an
-- invitation only, whatever its sign-in provider says.
CREATE TABLE "former_memberships" (
	"user_id" text NOT NULL REFERENCES "users"("id") ON DELETE cascade,
	"org_id" text NOT NULL REFERENCES "organizations"("id") ON DELETE cascade,
	"ended_at" bigint NOT NULL,
	CONSTRAINT "former_memberships_pk" PRIMARY KEY("user_id","org_id")
);--> statement-breakpoint
CREATE INDEX "former_memberships_org_idx" ON "former_memberships" ("org_id");
