ALTER TABLE "users" ADD COLUMN "is_superadmin" boolean DEFAULT false NOT NULL;--> statement-breakpoint
-- Former single role 'superadmin' becomes the platform flag; the organisation
-- role of an account without organisation is 'member' (it grants nothing there).
UPDATE "users" SET "is_superadmin" = true, "role" = 'member' WHERE "role" = 'superadmin';
