import {index, integer, sqliteTable, text} from 'drizzle-orm/sqlite-core'
import type {PhotoAttribution} from '../../../shared/tagPhotos'
import {tags} from './tags'

/**
 * Extra photos of a tag (a performer's gallery). The fixed main/alt/avatar/header slots stay
 * as files next to the tag; these are open-ended and ordered. The file lives at
 * `media/tag-photos/<id>.jpg`. Rows go away with the tag.
 */
export const tagPhotos = sqliteTable('tagPhotos', {
  id: integer('id').primaryKey({autoIncrement: true}),
  tagId: integer('tagId').notNull().references(() => tags.id, {onDelete: 'cascade'}),
  sortOrder: integer('sortOrder').notNull().default(0),
  /** `upload`, `url`, `scraper`, `import` or `library`. */
  source: text('source').notNull().default('upload'),
  width: integer('width').notNull().default(0),
  height: integer('height').notNull().default(0),
  favorite: integer('favorite', {mode: 'boolean'}).notNull().default(false),
  caption: text('caption'),
  year: integer('year'),
  /** Library image this photo was made from (no foreign key: the photo is a copy and outlives it). */
  sourceMediaId: integer('sourceMediaId'),
  /** 64-bit average hash (16 hex chars) of the stored file; used to spot the same picture twice. */
  phash: text('phash'),
  attribution: text('attribution', {mode: 'json'}).$type<PhotoAttribution>(),
  createdAt: text('createdAt').notNull(),
}, (table) => ({
  tagOrderIdx: index('tagPhotos_tag_order_idx').on(table.tagId, table.sortOrder),
}))
