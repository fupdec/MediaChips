import {sqliteTable, text, integer, uniqueIndex, index} from 'drizzle-orm/sqlite-core'
import type {StorageAliasKind} from '../../../shared/sourceRootMapping'

/** One logical storage whose files can be reached through several roots. */
export const storageSources = sqliteTable('storageSources', {
  id: text('id').primaryKey(),
  name: text('name').notNull(),
  preferredAliasId: text('preferredAliasId'),
  createdAt: text('createdAt').notNull(),
})

/** A concrete root: a local mount, NAS/WebDAV folder or cloud folder. */
export const storageSourceAliases = sqliteTable('storageSourceAliases', {
  id: text('id').primaryKey(),
  sourceId: text('sourceId').notNull().references(() => storageSources.id, {onDelete: 'cascade'}),
  kind: text('kind').$type<StorageAliasKind>().notNull(),
  connectionId: text('connectionId').notNull().default(''),
  rootKey: text('rootKey').notNull(),
  createdAt: text('createdAt').notNull(),
}, t => ({
  sourceIdx: index('storage_source_aliases_source_idx').on(t.sourceId),
  rootIdx: uniqueIndex('storage_source_aliases_root_idx').on(t.kind, t.connectionId, t.rootKey),
}))

/** A proposed root pair. The app never accepts it without the user. */
export const storageSourceSuggestions = sqliteTable('storageSourceSuggestions', {
  id: text('id').primaryKey(),
  leftKind: text('leftKind').$type<StorageAliasKind>().notNull(),
  leftConnectionId: text('leftConnectionId').notNull().default(''),
  leftRootKey: text('leftRootKey').notNull(),
  rightKind: text('rightKind').$type<StorageAliasKind>().notNull(),
  rightConnectionId: text('rightConnectionId').notNull().default(''),
  rightRootKey: text('rightRootKey').notNull(),
  matchCount: integer('matchCount').notNull(),
  localCount: integer('localCount').notNull(),
  remoteCount: integer('remoteCount').notNull(),
  overlap: integer('overlap').notNull(),
  state: text('state').$type<'pending' | 'dismissed' | 'accepted'>().notNull().default('pending'),
  createdAt: text('createdAt').notNull(),
}, t => ({
  pairIdx: uniqueIndex('storage_source_suggestions_pair_idx').on(
    t.leftKind, t.leftConnectionId, t.leftRootKey, t.rightKind, t.rightConnectionId, t.rightRootKey,
  ),
}))
