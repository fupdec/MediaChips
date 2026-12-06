CREATE INDEX IF NOT EXISTS `marks_media_id_time_idx` ON `marks` (`mediaId`, `time`);--> statement-breakpoint
CREATE INDEX IF NOT EXISTS `marks_tag_id_idx` ON `marks` (`tagId`);
