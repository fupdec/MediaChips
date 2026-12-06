import { index, integer, sqliteTable, text } from 'drizzle-orm/sqlite-core'

export const marks = sqliteTable('marks', {
  id: integer('id').primaryKey({autoIncrement: true}),
  type: text('type'),
  text: text('text'),
  time: integer('time'),
  end: integer('end'),
  tagId: integer('tagId'),
  mediaId: integer('mediaId'),
  icon: text('icon'),
  deletedAt: text('deletedAt'),
}, (table) => ({
  // Marks of one video in time order (player, chapters, media delete/merge).
  mediaTimeIdx: index('marks_media_id_time_idx').on(table.mediaId, table.time),
  tagIdx: index('marks_tag_id_idx').on(table.tagId),
}))
