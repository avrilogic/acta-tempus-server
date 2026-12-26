-- The API key a file came with; empty for what a person attached. Taking back an
-- agent's booking removes its own files along and stops at a person's.
ALTER TABLE "documents" ADD COLUMN "key_id" text;--> statement-breakpoint
ALTER TABLE "documents" ADD CONSTRAINT "documents_key_id_api_keys_id_fk" FOREIGN KEY ("key_id") REFERENCES "public"."api_keys"("id") ON DELETE set null ON UPDATE no action;
