import { integer, real, sqliteTable, text } from 'drizzle-orm/sqlite-core'

export const mediaTypes = sqliteTable('mediaTypes', {
  id: integer('id').primaryKey({autoIncrement: true}),
  name: text('name'),
  icon: text('icon'),
  extensions: text('extensions'),
  order: integer('order'),
  hidden: integer('hidden', {mode: 'boolean'}).default(false),
  custom: integer('custom', {mode: 'boolean'}).default(true),
  type: text('type'),
  /** Card picture ratio (width / height) of a custom section; null keeps the ratio of its kind. */
  imageAspectRatio: real('imageAspectRatio'),
  createdAt: text('createdAt').notNull(),
  updatedAt: text('updatedAt').notNull(),
})
