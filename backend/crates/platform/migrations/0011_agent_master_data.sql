CREATE TABLE "master_data_changes" (
	"seq" bigserial PRIMARY KEY NOT NULL,
	"op_id" text NOT NULL,
	"org_id" text NOT NULL,
	"entity" text NOT NULL,
	"row_id" text NOT NULL,
	"kind" text NOT NULL,
	"at" bigint NOT NULL,
	"actor_id" text,
	"via" text NOT NULL,
	"key_id" text,
	"revert_of" text,
	"before" jsonb,
	"after" jsonb,
	CONSTRAINT "master_data_changes_entity_check" CHECK ("master_data_changes"."entity" in ('customer', 'project', 'activity')),
	CONSTRAINT "master_data_changes_kind_check" CHECK ("master_data_changes"."kind" in ('created', 'updated', 'deleted'))
);
--> statement-breakpoint
ALTER TABLE "activities" ADD COLUMN "agent_via" text;--> statement-breakpoint
ALTER TABLE "api_keys" ADD COLUMN "write_window_unlimited" boolean DEFAULT false NOT NULL;--> statement-breakpoint
ALTER TABLE "customers" ADD COLUMN "agent_via" text;--> statement-breakpoint
ALTER TABLE "projects" ADD COLUMN "agent_via" text;--> statement-breakpoint
ALTER TABLE "master_data_changes" ADD CONSTRAINT "master_data_changes_org_id_organizations_id_fk" FOREIGN KEY ("org_id") REFERENCES "public"."organizations"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "master_data_changes" ADD CONSTRAINT "master_data_changes_actor_id_users_id_fk" FOREIGN KEY ("actor_id") REFERENCES "public"."users"("id") ON DELETE set null ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "master_data_changes" ADD CONSTRAINT "master_data_changes_key_id_api_keys_id_fk" FOREIGN KEY ("key_id") REFERENCES "public"."api_keys"("id") ON DELETE set null ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "master_data_changes_row_idx" ON "master_data_changes" USING btree ("entity","row_id","seq");--> statement-breakpoint
CREATE INDEX "master_data_changes_op_idx" ON "master_data_changes" USING btree ("op_id");--> statement-breakpoint
CREATE INDEX "master_data_changes_org_seq_idx" ON "master_data_changes" USING btree ("org_id","seq");--> statement-breakpoint
CREATE INDEX "master_data_changes_key_at_idx" ON "master_data_changes" USING btree ("key_id","at");