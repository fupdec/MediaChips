import {integer, primaryKey, real, sqliteTable, text} from 'drizzle-orm/sqlite-core'
import {tags} from './tags'
import {tagPhotos} from './tagPhotos'

/**
 * Where the main image, avatar and header of a tag come from: a photo plus a crop (shares of
 * the photo, all null = automatic crop). The rendered file stays at
 * `meta/<metaId>/<tagId>_<slot>.jpg`. Deleting the photo keeps the row (photoId becomes null)
 * and the rendered file; deleting the tag removes the rows.
 */
export const tagImageSlots = sqliteTable('tagImageSlots', {
  tagId: integer('tagId').notNull().references(() => tags.id, {onDelete: 'cascade'}),
  /** `main`, `avatar` or `header`. */
  slot: text('slot').notNull(),
  photoId: integer('photoId').references(() => tagPhotos.id, {onDelete: 'set null'}),
  cropX: real('cropX'),
  cropY: real('cropY'),
  cropW: real('cropW'),
  cropH: real('cropH'),
  updatedAt: text('updatedAt').notNull(),
}, (table) => ({
  pk: primaryKey({columns: [table.tagId, table.slot]}),
}))
