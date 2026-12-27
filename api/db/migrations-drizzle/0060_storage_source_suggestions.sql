CREATE TABLE IF NOT EXISTS `storageSourceSuggestions` (
	`id` text PRIMARY KEY NOT NULL,
	`leftKind` text NOT NULL,
	`leftConnectionId` text NOT NULL DEFAULT '',
	`leftRootKey` text NOT NULL,
	`rightKind` text NOT NULL,
	`rightConnectionId` text NOT NULL DEFAULT '',
	`rightRootKey` text NOT NULL,
	`matchCount` integer NOT NULL,
	`localCount` integer NOT NULL,
	`remoteCount` integer NOT NULL,
	`overlap` integer NOT NULL,
	`state` text NOT NULL DEFAULT 'pending',
	`createdAt` text NOT NULL
);
--> statement-breakpoint
CREATE UNIQUE INDEX IF NOT EXISTS `storage_source_suggestions_pair_idx` ON `storageSourceSuggestions` (`leftKind`, `leftConnectionId`, `leftRootKey`, `rightKind`, `rightConnectionId`, `rightRootKey`);
