CREATE TABLE IF NOT EXISTS "galleries" (
  "id" integer PRIMARY KEY AUTOINCREMENT NOT NULL,
  "title" text NOT NULL,
  "kind" text NOT NULL DEFAULT 'manual',
  "path" text,
  "coverMediaId" integer REFERENCES "media"("id") ON DELETE SET NULL,
  "date" text,
  "details" text,
  "rating" integer NOT NULL DEFAULT 0,
  "favorite" integer NOT NULL DEFAULT 0,
  "hidden" integer NOT NULL DEFAULT 0,
  "createdAt" text NOT NULL,
  "updatedAt" text NOT NULL
);
--> statement-breakpoint
CREATE UNIQUE INDEX IF NOT EXISTS "galleries_path_unique_idx" ON "galleries" ("path");
--> statement-breakpoint
CREATE TABLE IF NOT EXISTS "galleryImages" (
  "galleryId" integer NOT NULL REFERENCES "galleries"("id") ON DELETE CASCADE,
  "mediaId" integer NOT NULL REFERENCES "media"("id") ON DELETE CASCADE,
  "sortOrder" integer NOT NULL DEFAULT 0,
  PRIMARY KEY ("galleryId", "mediaId")
);
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS "gallery_images_media_idx" ON "galleryImages" ("mediaId");
--> statement-breakpoint
CREATE TABLE IF NOT EXISTS "tagsInGalleries" (
  "galleryId" integer NOT NULL REFERENCES "galleries"("id") ON DELETE CASCADE,
  "tagId" integer NOT NULL REFERENCES "tags"("id") ON DELETE CASCADE,
  "metaId" integer NOT NULL,
  PRIMARY KEY ("galleryId", "tagId", "metaId")
);
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS "tags_in_galleries_tag_idx" ON "tagsInGalleries" ("tagId");
