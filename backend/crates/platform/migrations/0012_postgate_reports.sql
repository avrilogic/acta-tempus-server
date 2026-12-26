CREATE TABLE "agent_report_updates" (
	"id" bigserial PRIMARY KEY NOT NULL,
	"report_id" text NOT NULL,
	"seq" bigint NOT NULL,
	"kind" text NOT NULL,
	"status" text,
	"text" text,
	"author" text,
	"issue_url" text,
	"at" bigint NOT NULL,
	CONSTRAINT "agent_report_updates_kind_check" CHECK ("agent_report_updates"."kind" in ('reply', 'status', 'forwarded', 'deleted'))
);
--> statement-breakpoint
ALTER TABLE "agent_report_jobs" DROP CONSTRAINT "agent_report_jobs_action_check";--> statement-breakpoint
ALTER TABLE "agent_reports" ADD COLUMN "postgate_ticket" text;--> statement-breakpoint
ALTER TABLE "agent_reports" ADD COLUMN "postgate_number" integer;--> statement-breakpoint
ALTER TABLE "agent_reports" ADD COLUMN "postgate_deleted_at" bigint;--> statement-breakpoint
ALTER TABLE "agent_report_updates" ADD CONSTRAINT "agent_report_updates_report_id_agent_reports_id_fk" FOREIGN KEY ("report_id") REFERENCES "public"."agent_reports"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "agent_report_updates_report_at_idx" ON "agent_report_updates" USING btree ("report_id","at");--> statement-breakpoint
CREATE INDEX "agent_reports_postgate_ticket_idx" ON "agent_reports" USING btree ("postgate_ticket");--> statement-breakpoint
ALTER TABLE "agent_report_jobs" ADD CONSTRAINT "agent_report_jobs_action_check" CHECK ("agent_report_jobs"."action" in ('create', 'append', 'attach', 'comment', 'close', 'reopen'));