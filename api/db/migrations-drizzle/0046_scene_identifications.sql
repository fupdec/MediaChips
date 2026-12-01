CREATE TABLE IF NOT EXISTS "sceneIdentifications" (
  "mediaId" integer NOT NULL REFERENCES "media"("id") ON DELETE CASCADE,
  "provider" text NOT NULL,
  "status" text NOT NULL,
  "sceneId" text,
  "method" text,
  "confidence" real,
  "checkedAt" text NOT NULL,
  PRIMARY KEY ("mediaId", "provider")
);
