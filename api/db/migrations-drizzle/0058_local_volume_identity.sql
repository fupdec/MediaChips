CREATE TABLE IF NOT EXISTS `localVolumes` (
	`id` text PRIMARY KEY NOT NULL,
	`mountPath` text NOT NULL,
	`previousMountPath` text,
	`label` text,
	`observedAt` integer
);
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS `local_volumes_mount_idx` ON `localVolumes` (`mountPath`);
--> statement-breakpoint
ALTER TABLE `copyDiscoveryAutoRoots` ADD `volumeId` text;
--> statement-breakpoint
ALTER TABLE `copyDiscoveryAutoRoots` ADD `relativeKey` text;
--> statement-breakpoint
ALTER TABLE `verifiedMediaCopies` ADD `volumeId` text;
--> statement-breakpoint
ALTER TABLE `verifiedMediaCopies` ADD `relativePath` text;
--> statement-breakpoint
ALTER TABLE `media` ADD `volumeId` text;
--> statement-breakpoint
ALTER TABLE `media` ADD `relativePath` text;
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS `verified_media_copies_volume_idx` ON `verifiedMediaCopies` (`volumeId`);
--> statement-breakpoint
CREATE INDEX IF NOT EXISTS `media_volume_idx` ON `media` (`volumeId`);
