import {integer, primaryKey, sqliteTable, text} from 'drizzle-orm/sqlite-core'

// Keep evidence even after a user removes an assignment: it must not be re-added or
// mistaken for a human training example after a restart or a history undo.
export const automaticTagAssignments = sqliteTable('automaticTagAssignments', {
  mediaId: integer('mediaId').notNull(),
  tagId: integer('tagId').notNull(),
  metaId: integer('metaId').notNull(),
  neighborIds: text('neighborIds').notNull(),
  createdAt: text('createdAt').notNull(),
}, table => ({pk: primaryKey({columns: [table.mediaId, table.tagId, table.metaId]})}))

export const automaticTagScans = sqliteTable('automaticTagScans', {
  mediaId: integer('mediaId').primaryKey(),
  signature: text('signature').notNull(),
  embeddingUpdatedAt: text('embeddingUpdatedAt').notNull(),
  retryAfter: integer('retryAfter').notNull().default(0),
})
