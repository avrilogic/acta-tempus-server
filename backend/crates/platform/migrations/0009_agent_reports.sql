CREATE TABLE "agent_report_jobs" (
	"id" bigserial PRIMARY KEY NOT NULL,
	"report_id" text NOT NULL,
	"action" text NOT NULL,
	"body" text,
	"attempts" integer DEFAULT 0 NOT NULL,
	"next_at" bigint NOT NULL,
	"last_error" text,
	"created_at" bigint NOT NULL,
	CONSTRAINT "agent_report_jobs_action_check" CHECK ("agent_report_jobs"."action" in ('create', 'attach', 'comment', 'close', 'reopen'))
);
--> statement-breakpoint
CREATE TABLE "agent_report_sends" (
	"id" text PRIMARY KEY NOT NULL,
	"report_id" text NOT NULL,
	"key_id" text,
	"request_id" text NOT NULL,
	"at" bigint NOT NULL,
	"repeat" boolean NOT NULL,
	"reopened" boolean DEFAULT false NOT NULL,
	"text" text,
	"tool" text,
	"arguments" text,
	"result" text,
	"answer" jsonb NOT NULL
);
--> statement-breakpoint
CREATE TABLE "agent_reports" (
	"id" text PRIMARY KEY NOT NULL,
	"number" serial NOT NULL,
	"source" text DEFAULT 'agent' NOT NULL,
	"kind" text NOT NULL,
	"title" text NOT NULL,
	"title_key" text NOT NULL,
	"text" text NOT NULL,
	"tool" text,
	"arguments" text,
	"result" text,
	"status" text DEFAULT 'open' NOT NULL,
	"note" text,
	"closed_at" bigint,
	"closed_by" text,
	"user_id" text,
	"key_id" text,
	"org_id" text,
	"person_name" text NOT NULL,
	"org_name" text,
	"key_name" text,
	"key_prefix" text,
	"client" text NOT NULL,
	"app_version" text NOT NULL,
	"count" integer DEFAULT 1 NOT NULL,
	"created_at" bigint NOT NULL,
	"last_at" bigint NOT NULL,
	"gitea_issue" integer,
	"gitea_url" text,
	"page" text,
	"browser" text,
	"screenshot_type" text,
	"screenshot_size" integer,
	CONSTRAINT "agent_reports_number_unique" UNIQUE("number"),
	CONSTRAINT "agent_reports_kind_check" CHECK ("agent_reports"."kind" in ('bug', 'idea', 'note')),
	CONSTRAINT "agent_reports_status_check" CHECK ("agent_reports"."status" in ('open', 'done', 'discarded')),
	CONSTRAINT "agent_reports_source_check" CHECK ("agent_reports"."source" in ('agent', 'person'))
);
--> statement-breakpoint
ALTER TABLE "agent_report_jobs" ADD CONSTRAINT "agent_report_jobs_report_id_agent_reports_id_fk" FOREIGN KEY ("report_id") REFERENCES "public"."agent_reports"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "agent_report_sends" ADD CONSTRAINT "agent_report_sends_report_id_agent_reports_id_fk" FOREIGN KEY ("report_id") REFERENCES "public"."agent_reports"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "agent_report_sends" ADD CONSTRAINT "agent_report_sends_key_id_api_keys_id_fk" FOREIGN KEY ("key_id") REFERENCES "public"."api_keys"("id") ON DELETE set null ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "agent_reports" ADD CONSTRAINT "agent_reports_closed_by_users_id_fk" FOREIGN KEY ("closed_by") REFERENCES "public"."users"("id") ON DELETE set null ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "agent_reports" ADD CONSTRAINT "agent_reports_user_id_users_id_fk" FOREIGN KEY ("user_id") REFERENCES "public"."users"("id") ON DELETE set null ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "agent_reports" ADD CONSTRAINT "agent_reports_key_id_api_keys_id_fk" FOREIGN KEY ("key_id") REFERENCES "public"."api_keys"("id") ON DELETE set null ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "agent_reports" ADD CONSTRAINT "agent_reports_org_id_organizations_id_fk" FOREIGN KEY ("org_id") REFERENCES "public"."organizations"("id") ON DELETE set null ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "agent_report_jobs_next_idx" ON "agent_report_jobs" USING btree ("next_at");--> statement-breakpoint
CREATE INDEX "agent_report_jobs_report_idx" ON "agent_report_jobs" USING btree ("report_id","id");--> statement-breakpoint
CREATE UNIQUE INDEX "agent_report_sends_key_request_idx" ON "agent_report_sends" USING btree ("key_id","request_id");--> statement-breakpoint
CREATE INDEX "agent_report_sends_key_at_idx" ON "agent_report_sends" USING btree ("key_id","at");--> statement-breakpoint
CREATE INDEX "agent_report_sends_report_at_idx" ON "agent_report_sends" USING btree ("report_id","at");--> statement-breakpoint
CREATE INDEX "agent_reports_status_last_idx" ON "agent_reports" USING btree ("status","last_at");--> statement-breakpoint
CREATE INDEX "agent_reports_user_created_idx" ON "agent_reports" USING btree ("user_id","created_at");--> statement-breakpoint
CREATE INDEX "agent_reports_key_title_idx" ON "agent_reports" USING btree ("key_id","title_key");--> statement-breakpoint
CREATE INDEX "agent_reports_closed_idx" ON "agent_reports" USING btree ("closed_at");--> statement-breakpoint
CREATE INDEX "agent_reports_gitea_issue_idx" ON "agent_reports" USING btree ("gitea_issue");