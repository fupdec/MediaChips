ALTER TABLE "tagPhotos" ADD COLUMN "favorite" integer NOT NULL DEFAULT 0;
--> statement-breakpoint
ALTER TABLE "tagPhotos" ADD COLUMN "caption" text;
--> statement-breakpoint
ALTER TABLE "tagPhotos" ADD COLUMN "year" integer;
--> statement-breakpoint
ALTER TABLE "tagPhotos" ADD COLUMN "sourceMediaId" integer;
