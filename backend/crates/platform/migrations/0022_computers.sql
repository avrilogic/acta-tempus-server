-- specs/025: programs on a computer of a person that give out its day, and what agents
-- ask them. Both are of the moment: a computer says every 45 seconds that it is there, a
-- question with its answer lives for seconds. So neither goes into the log or a backup.
CREATE UNLOGGED TABLE "computers" (
	"key_id" text PRIMARY KEY NOT NULL REFERENCES "api_keys"("id") ON DELETE CASCADE,
	"seen_at" bigint NOT NULL
);
CREATE UNLOGGED TABLE "computer_questions" (
	"id" text PRIMARY KEY NOT NULL,
	"key_id" text NOT NULL REFERENCES "api_keys"("id") ON DELETE CASCADE,
	"day" text NOT NULL,
	"asked_by" text NOT NULL,
	"taken_at" bigint,
	"answer" text,
	"expires_at" bigint NOT NULL
);
CREATE INDEX "computer_questions_key_idx" ON "computer_questions" USING btree ("key_id");
