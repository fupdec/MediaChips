CREATE TABLE IF NOT EXISTS `mediaMergeProposals` (
	`id` text PRIMARY KEY NOT NULL,
	`cardIds` text NOT NULL,
	`versions` text NOT NULL,
	`state` text NOT NULL DEFAULT 'pending',
	`createdAt` text NOT NULL
);
--> statement-breakpoint
CREATE UNIQUE INDEX IF NOT EXISTS `media_merge_proposals_cards_idx` ON `mediaMergeProposals` (`cardIds`, `versions`);
