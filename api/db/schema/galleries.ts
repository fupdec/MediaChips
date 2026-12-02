import {index, integer, primaryKey, sqliteTable, text, uniqueIndex} from 'drizzle-orm/sqlite-core'
import {media} from './media'
import {tags} from './tags'

/**
 * A gallery groups images. `folder` and `zip` galleries are found by scanning (identified by
 * `path`); `manual` ones are hand-picked. A hidden auto gallery stays as a row so the next scan
 * does not bring it back.
 */
export const galleries = sqliteTable('galleries', {
  id: integer('id').primaryKey({autoIncrement: true}),
  title: text('title').notNull(),
  kind: text('kind').notNull().default('manual'),
  path: text('path'),
  coverMediaId: integer('coverMediaId').references(() => media.id, {onDelete: 'set null'}),
  date: text('date'),
  details: text('details'),
  rating: integer('rating').notNull().default(0),
  favorite: integer('favorite', {mode: 'boolean'}).notNull().default(false),
  hidden: integer('hidden', {mode: 'boolean'}).notNull().default(false),
  createdAt: text('createdAt').notNull(),
  updatedAt: text('updatedAt').notNull(),
}, (table) => ({
  pathUnique: uniqueIndex('galleries_path_unique_idx').on(table.path),
}))

export const galleryImages = sqliteTable('galleryImages', {
  galleryId: integer('galleryId').notNull().references(() => galleries.id, {onDelete: 'cascade'}),
  mediaId: integer('mediaId').notNull().references(() => media.id, {onDelete: 'cascade'}),
  sortOrder: integer('sortOrder').notNull().default(0),
}, (table) => ({
  pk: primaryKey({columns: [table.galleryId, table.mediaId]}),
  mediaIdx: index('gallery_images_media_idx').on(table.mediaId),
}))

export const tagsInGalleries = sqliteTable('tagsInGalleries', {
  galleryId: integer('galleryId').notNull().references(() => galleries.id, {onDelete: 'cascade'}),
  tagId: integer('tagId').notNull().references(() => tags.id, {onDelete: 'cascade'}),
  metaId: integer('metaId').notNull(),
}, (table) => ({
  pk: primaryKey({columns: [table.galleryId, table.tagId, table.metaId]}),
  tagIdx: index('tags_in_galleries_tag_idx').on(table.tagId),
}))
