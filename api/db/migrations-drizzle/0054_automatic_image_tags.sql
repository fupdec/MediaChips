CREATE TABLE `automaticTagAssignments` (
  `mediaId` integer NOT NULL,
  `tagId` integer NOT NULL,
  `metaId` integer NOT NULL,
  `neighborIds` text NOT NULL,
  `createdAt` text NOT NULL,
  PRIMARY KEY (`mediaId`, `tagId`, `metaId`)
);
--> statement-breakpoint
CREATE TABLE `automaticTagScans` (
  `mediaId` integer PRIMARY KEY NOT NULL,
  `signature` text NOT NULL,
  `embeddingUpdatedAt` text NOT NULL,
  `retryAfter` integer DEFAULT 0 NOT NULL
);
