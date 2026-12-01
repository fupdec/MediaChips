import {integer, primaryKey, real, sqliteTable, text} from 'drizzle-orm/sqlite-core'
import {media} from './media'

export const SCENE_IDENTIFICATION_STATUSES = ['matched', 'not_found'] as const
export type SceneIdentificationStatus = (typeof SCENE_IDENTIFICATION_STATUSES)[number]

/**
 * Remembers which files were already looked up on a scene database, so "identify the rest"
 * does not repeat lookups and never overwrites data the user already accepted.
 * One row per file and provider (`tpdb` today); deleted together with the media.
 */
export const sceneIdentifications = sqliteTable('sceneIdentifications', {
  mediaId: integer('mediaId').notNull().references(() => media.id, {onDelete: 'cascade'}),
  provider: text('provider').notNull(),
  status: text('status').$type<SceneIdentificationStatus>().notNull(),
  sceneId: text('sceneId'),
  /** How it was found: `oshash`, `search`, `review` or `manual`. */
  method: text('method'),
  confidence: real('confidence'),
  checkedAt: text('checkedAt').notNull(),
}, (table) => ({
  pk: primaryKey({columns: [table.mediaId, table.provider]}),
}))
