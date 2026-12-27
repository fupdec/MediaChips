import {sqliteTable, text, integer, uniqueIndex} from 'drizzle-orm/sqlite-core'

/** Two or more cards that share the same bytes. Merge waits for confirmation. */
export const mediaMergeProposals = sqliteTable('mediaMergeProposals', {
  id: text('id').primaryKey(),
  cardIds: text('cardIds').notNull(),
  versions: text('versions').notNull(),
  state: text('state').$type<'pending' | 'dismissed' | 'merged'>().notNull().default('pending'),
  createdAt: text('createdAt').notNull(),
}, t => ({
  pairIdx: uniqueIndex('media_merge_proposals_cards_idx').on(t.cardIds, t.versions),
}))
