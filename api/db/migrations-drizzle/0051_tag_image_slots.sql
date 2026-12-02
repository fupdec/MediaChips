CREATE TABLE IF NOT EXISTS "tagImageSlots" (
  "tagId" integer NOT NULL REFERENCES "tags"("id") ON DELETE CASCADE,
  "slot" text NOT NULL,
  "photoId" integer REFERENCES "tagPhotos"("id") ON DELETE SET NULL,
  "cropX" real,
  "cropY" real,
  "cropW" real,
  "cropH" real,
  "updatedAt" text NOT NULL,
  PRIMARY KEY ("tagId", "slot")
);
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS "tagImageSlots_photo_idx" ON "tagImageSlots" ("photoId");
