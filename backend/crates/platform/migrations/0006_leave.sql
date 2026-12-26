CREATE TABLE "leave_adjustments" (
	"id" text PRIMARY KEY NOT NULL,
	"user_id" text NOT NULL,
	"org_id" text NOT NULL,
	"year" integer NOT NULL,
	"kind" text NOT NULL,
	"days" double precision NOT NULL,
	"effective_on" timestamp with time zone,
	"note" text DEFAULT '' NOT NULL,
	"created_by" text,
	"created_at" bigint NOT NULL
);
--> statement-breakpoint
CREATE TABLE "leave_years" (
	"user_id" text NOT NULL,
	"org_id" text NOT NULL,
	"year" integer NOT NULL,
	"override_days" double precision,
	"override_note" text DEFAULT '' NOT NULL,
	"carry_in" double precision,
	"carryover_until" text,
	"updated_by" text,
	"updated_at" bigint NOT NULL,
	CONSTRAINT "leave_years_user_id_org_id_year_pk" PRIMARY KEY("user_id","org_id","year")
);
--> statement-breakpoint
CREATE TABLE "leaves" (
	"id" text PRIMARY KEY NOT NULL,
	"org_id" text NOT NULL,
	"user_id" text NOT NULL,
	"date_from" timestamp with time zone NOT NULL,
	"date_to" timestamp with time zone NOT NULL,
	"half_start" boolean DEFAULT false NOT NULL,
	"half_end" boolean DEFAULT false NOT NULL,
	"status" text NOT NULL,
	"note" text DEFAULT '' NOT NULL,
	"decision_note" text DEFAULT '' NOT NULL,
	"decided_by" text,
	"decided_at" bigint,
	"created_by" text,
	"created_at" bigint NOT NULL,
	"updated_at" bigint NOT NULL,
	"version" integer DEFAULT 1 NOT NULL,
	CONSTRAINT "leaves_range_check" CHECK ("leaves"."date_to" >= "leaves"."date_from")
);
--> statement-breakpoint
CREATE TABLE "special_days" (
	"id" text PRIMARY KEY NOT NULL,
	"org_id" text NOT NULL,
	"user_id" text,
	"kind" text NOT NULL,
	"half_day" boolean DEFAULT false NOT NULL,
	"date_from" timestamp with time zone NOT NULL,
	"date_to" timestamp with time zone NOT NULL,
	"yearly" boolean DEFAULT false NOT NULL,
	"note" text DEFAULT '' NOT NULL,
	"created_by" text,
	"created_at" bigint NOT NULL,
	CONSTRAINT "special_days_range_check" CHECK ("special_days"."date_to" >= "special_days"."date_from"),
	CONSTRAINT "special_days_yearly_check" CHECK (not "special_days"."yearly" or "special_days"."date_to" = "special_days"."date_from")
);
--> statement-breakpoint
ALTER TABLE "organizations" ADD COLUMN "leave_approval" boolean DEFAULT true NOT NULL;--> statement-breakpoint
ALTER TABLE "organizations" ADD COLUMN "leave_carryover_until" text DEFAULT '03-31' NOT NULL;--> statement-breakpoint
ALTER TABLE "organizations" ADD COLUMN "default_leave_days" double precision;--> statement-breakpoint
ALTER TABLE "work_time_contracts" ADD COLUMN "leave_days_per_year" double precision;--> statement-breakpoint
ALTER TABLE "work_time_contracts" ADD COLUMN "work_days" text;--> statement-breakpoint
ALTER TABLE "work_time_contracts" ADD COLUMN "employer" text DEFAULT '' NOT NULL;--> statement-breakpoint
ALTER TABLE "leave_adjustments" ADD CONSTRAINT "leave_adjustments_user_id_users_id_fk" FOREIGN KEY ("user_id") REFERENCES "public"."users"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "leave_adjustments" ADD CONSTRAINT "leave_adjustments_org_id_organizations_id_fk" FOREIGN KEY ("org_id") REFERENCES "public"."organizations"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "leave_adjustments" ADD CONSTRAINT "leave_adjustments_created_by_users_id_fk" FOREIGN KEY ("created_by") REFERENCES "public"."users"("id") ON DELETE set null ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "leave_years" ADD CONSTRAINT "leave_years_user_id_users_id_fk" FOREIGN KEY ("user_id") REFERENCES "public"."users"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "leave_years" ADD CONSTRAINT "leave_years_org_id_organizations_id_fk" FOREIGN KEY ("org_id") REFERENCES "public"."organizations"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "leave_years" ADD CONSTRAINT "leave_years_updated_by_users_id_fk" FOREIGN KEY ("updated_by") REFERENCES "public"."users"("id") ON DELETE set null ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "leaves" ADD CONSTRAINT "leaves_org_id_organizations_id_fk" FOREIGN KEY ("org_id") REFERENCES "public"."organizations"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "leaves" ADD CONSTRAINT "leaves_user_id_users_id_fk" FOREIGN KEY ("user_id") REFERENCES "public"."users"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "leaves" ADD CONSTRAINT "leaves_decided_by_users_id_fk" FOREIGN KEY ("decided_by") REFERENCES "public"."users"("id") ON DELETE set null ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "leaves" ADD CONSTRAINT "leaves_created_by_users_id_fk" FOREIGN KEY ("created_by") REFERENCES "public"."users"("id") ON DELETE set null ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "special_days" ADD CONSTRAINT "special_days_org_id_organizations_id_fk" FOREIGN KEY ("org_id") REFERENCES "public"."organizations"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "special_days" ADD CONSTRAINT "special_days_user_id_users_id_fk" FOREIGN KEY ("user_id") REFERENCES "public"."users"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "special_days" ADD CONSTRAINT "special_days_created_by_users_id_fk" FOREIGN KEY ("created_by") REFERENCES "public"."users"("id") ON DELETE set null ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "leave_adjustments_org_user_year_idx" ON "leave_adjustments" USING btree ("org_id","user_id","year");--> statement-breakpoint
CREATE INDEX "leaves_org_user_from_idx" ON "leaves" USING btree ("org_id","user_id","date_from");--> statement-breakpoint
CREATE INDEX "leaves_org_status_idx" ON "leaves" USING btree ("org_id","status");--> statement-breakpoint
CREATE INDEX "special_days_org_from_idx" ON "special_days" USING btree ("org_id","date_from");--> statement-breakpoint
-- specs/010 D11: copy the organisations' own holidays and single days of leave,
-- keeping their IDs. The originals stay for the previous release; the new code
-- reads a legacy row only where no copy with its ID exists.
INSERT INTO "special_days" ("id", "org_id", "user_id", "kind", "half_day", "date_from", "date_to", "yearly", "note", "created_by", "created_at")
SELECT "id", "org_id", NULL, 'holiday', "half_day", "date", "date", false, "note", NULL, "created_at"
FROM "work_absences" WHERE "user_id" IS NULL AND "type" = 'holiday'
ON CONFLICT ("id") DO NOTHING;--> statement-breakpoint
INSERT INTO "leaves" ("id", "org_id", "user_id", "date_from", "date_to", "half_start", "half_end", "status", "note", "created_by", "created_at", "updated_at")
SELECT "id", "org_id", "user_id", "date", "date", "half_day", false, 'approved', "note", "user_id", "created_at", "created_at"
FROM "work_absences" WHERE "user_id" IS NOT NULL AND "type" = 'vacation'
ON CONFLICT ("id") DO NOTHING;