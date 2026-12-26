CREATE TABLE "agent_timer_ops" (
	"op_id" text PRIMARY KEY NOT NULL,
	"user_id" text NOT NULL,
	"org_id" text NOT NULL,
	"key_id" text,
	"kind" text NOT NULL,
	"previous" jsonb,
	"after_version" integer,
	"at" bigint NOT NULL
);
--> statement-breakpoint
ALTER TABLE "agent_timer_ops" ADD CONSTRAINT "agent_timer_ops_user_id_users_id_fk" FOREIGN KEY ("user_id") REFERENCES "public"."users"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "agent_timer_ops" ADD CONSTRAINT "agent_timer_ops_org_id_organizations_id_fk" FOREIGN KEY ("org_id") REFERENCES "public"."organizations"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "agent_timer_ops" ADD CONSTRAINT "agent_timer_ops_key_id_api_keys_id_fk" FOREIGN KEY ("key_id") REFERENCES "public"."api_keys"("id") ON DELETE set null ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "agent_timer_ops_user_at_idx" ON "agent_timer_ops" USING btree ("user_id","at");