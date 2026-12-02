CREATE TABLE IF NOT EXISTS "tagPhotos" (
  "id" integer PRIMARY KEY AUTOINCREMENT NOT NULL,
  "tagId" integer NOT NULL REFERENCES "tags"("id") ON DELETE CASCADE,
  "sortOrder" integer NOT NULL DEFAULT 0,
  "source" text NOT NULL DEFAULT 'upload',
  "width" integer NOT NULL DEFAULT 0,
  "height" integer NOT NULL DEFAULT 0,
  "createdAt" text NOT NULL
);
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS "tagPhotos_tag_order_idx" ON "tagPhotos" ("tagId", "sortOrder");
