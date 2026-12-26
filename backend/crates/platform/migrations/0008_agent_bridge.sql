CREATE TABLE "api_keys" (
	"id" text PRIMARY KEY NOT NULL,
	"user_id" text NOT NULL,
	"org_id" text NOT NULL,
	"name" text NOT NULL,
	"lookup" text NOT NULL,
	"secret_hash" text NOT NULL,
	"scopes" jsonb NOT NULL,
	"write_window_days" integer DEFAULT 14 NOT NULL,
	"expires_at" bigint NOT NULL,
	"created_at" bigint NOT NULL,
	"last_used_at" bigint,
	"revoked_at" bigint,
	CONSTRAINT "api_keys_lookup_unique" UNIQUE("lookup")
);
--> statement-breakpoint
CREATE TABLE "entry_changes" (
	"seq" bigserial PRIMARY KEY NOT NULL,
	"op_id" text NOT NULL,
	"entry_id" text NOT NULL,
	"user_id" text NOT NULL,
	"org_id" text NOT NULL,
	"kind" text NOT NULL,
	"at" bigint NOT NULL,
	"actor_id" text,
	"via" text NOT NULL,
	"key_id" text,
	"revert_of" text,
	"before" jsonb,
	"after" jsonb,
	CONSTRAINT "entry_changes_kind_check" CHECK ("entry_changes"."kind" in ('created', 'updated', 'deleted'))
);
--> statement-breakpoint
CREATE TABLE "mcp_requests" (
	"key_id" text NOT NULL,
	"request_id" text NOT NULL,
	"tool" text NOT NULL,
	"result" jsonb,
	"created_at" bigint NOT NULL,
	CONSTRAINT "mcp_requests_key_id_request_id_pk" PRIMARY KEY("key_id","request_id")
);
--> statement-breakpoint
ALTER TABLE "organizations" ADD COLUMN "agent_access" boolean DEFAULT false NOT NULL;--> statement-breakpoint
ALTER TABLE "organizations" ADD COLUMN "agent_write_window_max" integer DEFAULT 14 NOT NULL;--> statement-breakpoint
ALTER TABLE "time_entries" ADD COLUMN "version" integer DEFAULT 0 NOT NULL;--> statement-breakpoint
ALTER TABLE "time_entries" ADD COLUMN "agent_via" text;--> statement-breakpoint
ALTER TABLE "api_keys" ADD CONSTRAINT "api_keys_user_id_users_id_fk" FOREIGN KEY ("user_id") REFERENCES "public"."users"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "api_keys" ADD CONSTRAINT "api_keys_org_id_organizations_id_fk" FOREIGN KEY ("org_id") REFERENCES "public"."organizations"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "entry_changes" ADD CONSTRAINT "entry_changes_user_id_users_id_fk" FOREIGN KEY ("user_id") REFERENCES "public"."users"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "entry_changes" ADD CONSTRAINT "entry_changes_org_id_organizations_id_fk" FOREIGN KEY ("org_id") REFERENCES "public"."organizations"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "entry_changes" ADD CONSTRAINT "entry_changes_actor_id_users_id_fk" FOREIGN KEY ("actor_id") REFERENCES "public"."users"("id") ON DELETE set null ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "entry_changes" ADD CONSTRAINT "entry_changes_key_id_api_keys_id_fk" FOREIGN KEY ("key_id") REFERENCES "public"."api_keys"("id") ON DELETE set null ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "mcp_requests" ADD CONSTRAINT "mcp_requests_key_id_api_keys_id_fk" FOREIGN KEY ("key_id") REFERENCES "public"."api_keys"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "api_keys_user_created_idx" ON "api_keys" USING btree ("user_id","created_at");--> statement-breakpoint
CREATE INDEX "entry_changes_user_seq_idx" ON "entry_changes" USING btree ("user_id","seq");--> statement-breakpoint
CREATE INDEX "entry_changes_entry_seq_idx" ON "entry_changes" USING btree ("entry_id","seq");--> statement-breakpoint
CREATE INDEX "entry_changes_op_idx" ON "entry_changes" USING btree ("op_id");--> statement-breakpoint
CREATE INDEX "entry_changes_key_at_idx" ON "entry_changes" USING btree ("key_id","at");--> statement-breakpoint
CREATE INDEX "mcp_requests_key_created_idx" ON "mcp_requests" USING btree ("key_id","created_at");