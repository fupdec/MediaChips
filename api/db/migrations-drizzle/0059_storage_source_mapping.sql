CREATE TABLE IF NOT EXISTS `storageSources` (
	`id` text PRIMARY KEY NOT NULL,
	`name` text NOT NULL,
	`preferredAliasId` text,
	`createdAt` text NOT NULL
);
--> statement-breakpoint
CREATE TABLE IF NOT EXISTS `storageSourceAliases` (
	`id` text PRIMARY KEY NOT NULL,
	`sourceId` text NOT NULL REFERENCES `storageSources`(`id`) ON DELETE CASCADE,
	`kind` text NOT NULL,
	`connectionId` text NOT NULL DEFAULT '',
	`rootKey` text NOT NULL,
	`createdAt` text NOT NULL
);
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS `storage_source_aliases_source_idx` ON `storageSourceAliases` (`sourceId`);
--> statement-breakpoint
CREATE UNIQUE INDEX IF NOT EXISTS `storage_source_aliases_root_idx` ON `storageSourceAliases` (`kind`, `connectionId`, `rootKey`);
