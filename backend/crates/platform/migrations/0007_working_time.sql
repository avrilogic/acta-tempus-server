CREATE TABLE "recording_modes" (
	"id" text PRIMARY KEY NOT NULL,
	"org_id" text NOT NULL,
	"model_id" text,
	"valid_from" timestamp with time zone NOT NULL,
	"mode" text NOT NULL,
	"created_by" text,
	"created_at" bigint NOT NULL,
	CONSTRAINT "recording_modes_mode_check" CHECK ("recording_modes"."mode" in ('entries', 'clock'))
);
--> statement-breakpoint
CREATE TABLE "work_assignments" (
	"id" text PRIMARY KEY NOT NULL,
	"org_id" text NOT NULL,
	"user_id" text NOT NULL,
	"valid_from" timestamp with time zone NOT NULL,
	"model_id" text,
	"mode" text,
	"created_by" text,
	"created_at" bigint NOT NULL,
	CONSTRAINT "work_assignments_mode_check" CHECK ("work_assignments"."mode" is null or "work_assignments"."mode" in ('entries', 'clock'))
);
--> statement-breakpoint
CREATE TABLE "work_models" (
	"id" text PRIMARY KEY NOT NULL,
	"org_id" text NOT NULL,
	"name" text NOT NULL,
	"weekly_hours" double precision,
	"work_days" text,
	"leave_days" double precision,
	"created_by" text,
	"created_at" bigint NOT NULL,
	"updated_at" bigint NOT NULL
);
--> statement-breakpoint
ALTER TABLE "active_timers" ADD COLUMN "segments" jsonb DEFAULT '[]'::jsonb NOT NULL;--> statement-breakpoint
ALTER TABLE "active_timers" ADD COLUMN "undo" jsonb;--> statement-breakpoint
ALTER TABLE "recording_modes" ADD CONSTRAINT "recording_modes_org_id_organizations_id_fk" FOREIGN KEY ("org_id") REFERENCES "public"."organizations"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "recording_modes" ADD CONSTRAINT "recording_modes_model_id_work_models_id_fk" FOREIGN KEY ("model_id") REFERENCES "public"."work_models"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "recording_modes" ADD CONSTRAINT "recording_modes_created_by_users_id_fk" FOREIGN KEY ("created_by") REFERENCES "public"."users"("id") ON DELETE set null ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "work_assignments" ADD CONSTRAINT "work_assignments_org_id_organizations_id_fk" FOREIGN KEY ("org_id") REFERENCES "public"."organizations"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "work_assignments" ADD CONSTRAINT "work_assignments_user_id_users_id_fk" FOREIGN KEY ("user_id") REFERENCES "public"."users"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "work_assignments" ADD CONSTRAINT "work_assignments_model_id_work_models_id_fk" FOREIGN KEY ("model_id") REFERENCES "public"."work_models"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "work_assignments" ADD CONSTRAINT "work_assignments_created_by_users_id_fk" FOREIGN KEY ("created_by") REFERENCES "public"."users"("id") ON DELETE set null ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "work_models" ADD CONSTRAINT "work_models_org_id_organizations_id_fk" FOREIGN KEY ("org_id") REFERENCES "public"."organizations"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "work_models" ADD CONSTRAINT "work_models_created_by_users_id_fk" FOREIGN KEY ("created_by") REFERENCES "public"."users"("id") ON DELETE set null ON UPDATE no action;--> statement-breakpoint
CREATE UNIQUE INDEX "recording_modes_org_from_idx" ON "recording_modes" USING btree ("org_id","valid_from") WHERE "recording_modes"."model_id" is null;--> statement-breakpoint
CREATE UNIQUE INDEX "recording_modes_model_from_idx" ON "recording_modes" USING btree ("model_id","valid_from") WHERE "recording_modes"."model_id" is not null;--> statement-breakpoint
CREATE UNIQUE INDEX "work_assignments_org_user_from_idx" ON "work_assignments" USING btree ("org_id","user_id","valid_from");--> statement-breakpoint
CREATE INDEX "work_assignments_org_model_idx" ON "work_assignments" USING btree ("org_id","model_id");--> statement-breakpoint
CREATE UNIQUE INDEX "work_models_org_name_idx" ON "work_models" USING btree ("org_id",lower("name"));--> statement-breakpoint
-- specs/012 R5 (Q3 A): every existing organisation counts working time from the
-- Stempeluhr until now and from entries from today on, so recorded days keep
-- their saldo. now() rather than a midnight: valid_from is compared by its date
-- key in the app's TZ, which may differ from the session's time zone.
INSERT INTO "recording_modes" ("id", "org_id", "model_id", "valid_from", "mode", "created_by", "created_at")
SELECT 'rm_legacy_' || "id", "id", NULL, to_timestamp(0), 'clock', NULL, (extract(epoch from now()) * 1000)::bigint
FROM "organizations"
ON CONFLICT DO NOTHING;--> statement-breakpoint
INSERT INTO "recording_modes" ("id", "org_id", "model_id", "valid_from", "mode", "created_by", "created_at")
SELECT 'rm_rollout_' || "id", "id", NULL, now(), 'entries', NULL, (extract(epoch from now()) * 1000)::bigint
FROM "organizations"
ON CONFLICT DO NOTHING;
