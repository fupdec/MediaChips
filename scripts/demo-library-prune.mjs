/**
 * Trims a COPY of a library database down to the media under the given folders, for the public website
 * demo (scripts/record-demo-fixtures.mjs --only-roots). Never run it on a real library.
 *
 * Removes: media outside the roots (their marks, tag links, playlists entries, metadata cascade), tags no
 * remaining media uses (parents of used tags stay), trashed tags, faces and face enrollments (real people),
 * tag categories the cut left empty, folder (`path`) filters and the saved filters that held them,
 * playlists left empty, change history,
 * watched folders, remote sources and copy-discovery state.
 */
import os from 'node:os'
import path from 'node:path'

export const DEMO_TRASH_TAG_PREFIX = '__mediachips_trash__'

/** Settings the public demo always uses, whatever the recorded library has stored. */
export const DEMO_SETTINGS = {
  ratingAndFavoriteInCard: '0',
  // "N files without fingerprint" toasts point at Settings, which the demo hides.
  startupHealthNotifications: '0',
}

export function applyDemoSettings(db) {
  if (!tableExists(db, 'settings')) return
  const now = new Date().toISOString()
  const upsert = db.prepare(`INSERT INTO settings (option, value, createdAt, updatedAt) VALUES (?, ?, ?, ?)
    ON CONFLICT(option) DO UPDATE SET value = excluded.value, updatedAt = excluded.updatedAt`)
  for (const [option, value] of Object.entries(DEMO_SETTINGS)) upsert.run(option, value, now, now)
}

/** Absolute roots without a trailing separator; `~` means the home folder. */
export function normalizeDemoRoots(value, home = os.homedir()) {
  return String(value || '')
    .split(',')
    .map(root => root.trim())
    .filter(Boolean)
    .map(root => path.resolve(root.replace(/^~(?=$|[\\/])/, home)).replace(/[\\/]+$/, '') || path.sep)
}

export function isUnderDemoRoots(filePath, roots) {
  const normalized = String(filePath || '').replace(/\\/g, '/')
  return roots.some((root) => {
    const base = root.replace(/\\/g, '/')
    return normalized === base || normalized.startsWith(base.endsWith('/') ? base : `${base}/`)
  })
}

function tableExists(db, name) {
  return Boolean(db.prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?").get(name))
}

function columnsOf(db, table) {
  return db.prepare(`SELECT name FROM pragma_table_info('${table.replace(/'/g, "''")}')`).all().map(row => row.name)
}

/**
 * Libraries created before the foreign keys were added (older schemas) do not cascade: drop rows that still
 * point at removed media or tags in every table, whatever the schema version.
 */
function clearOrphans(db, column, target, skip = []) {
  const tables = db.prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND sql NOT LIKE 'CREATE VIRTUAL%'").all()
  for (const {name} of tables) {
    if (name === target || skip.includes(name) || !columnsOf(db, name).includes(column)) continue
    db.prepare(`DELETE FROM "${name}" WHERE "${column}" IS NOT NULL AND "${column}" NOT IN (SELECT id FROM "${target}")`).run()
  }
}

/** The category new tags go to (api/services/defaultTagCategory.ts): kept even when the cut empties it. */
export function findDemoDefaultCategoryId(db) {
  if (!tableExists(db, 'meta')) return null
  const columns = columnsOf(db, 'meta')
  if (!columns.includes('type')) return null
  const rows = db.prepare(`SELECT id, name${columns.includes('parser') ? ', parser' : ''} FROM meta WHERE type = 'array' ORDER BY id`).all()
  if (tableExists(db, 'settings')) {
    const configured = Number(db.prepare("SELECT value FROM settings WHERE option = 'defaultTagCategoryId'").get()?.value)
    if (rows.some(row => row.id === configured)) return configured
  }
  return (rows.find(row => Boolean(row.parser)) || rows.find(row => String(row.name).trim().toLowerCase() === 'tags'))?.id ?? null
}

function clear(db, table, where = '') {
  if (!tableExists(db, table)) return 0
  return db.prepare(`DELETE FROM "${table}" ${where}`).run().changes
}

/**
 * @param {import('better-sqlite3').Database} db an open copy of db.sqlite
 * @param {string[]} roots from normalizeDemoRoots()
 * @returns {{media: number, keptMedia: number, tags: number, keptTags: number}}
 */
export function pruneDemoLibrary(db, roots) {
  if (roots.length === 0) throw new Error('pruneDemoLibrary needs at least one root folder')
  db.pragma('foreign_keys = ON')
  const result = {media: 0, keptMedia: 0, tags: 0, keptTags: 0, categories: 0}

  db.transaction(() => {
    const outside = db.prepare('SELECT id, path FROM media').all().filter(row => !isUnderDemoRoots(row.path, roots))
    // mediaLocations -> sourceConnections has no cascade; drop locations before connections.
    clear(db, 'offlineCopies')
    clear(db, 'mediaLocations')
    const deleteMedia = db.prepare('DELETE FROM media WHERE id = ?')
    for (const row of outside) result.media += deleteMedia.run(row.id).changes

    clearOrphans(db, 'mediaId', 'media')
    for (const table of [
      'faces', 'faceEnrollments', 'changeHistory', 'watchedFolders', 'sourceCatalogEntries', 'sourceCatalogRoots',
      'sourceConnections', 'copyDiscoveryItems', 'copyDiscoveryJobs', 'copyDiscoveryIgnored',
      'copyDiscoveryAutoRequests', 'copyDiscoveryAutoRoots', 'originalOperationJobs',
    ]) clear(db, table)

    const used = new Set(db.prepare('SELECT DISTINCT tagId FROM tagsInMedia').all().map(row => row.tagId))
    if (tableExists(db, 'marks')) {
      for (const row of db.prepare('SELECT DISTINCT tagId FROM marks WHERE tagId IS NOT NULL').all()) used.add(row.tagId)
    }
    if (tableExists(db, 'tagsInTags')) {
      const parents = db.prepare('SELECT tagId, parentTagId FROM tagsInTags').all()
      let added = true
      while (added) {
        added = false
        for (const {tagId, parentTagId} of parents) {
          if (used.has(tagId) && parentTagId !== null && !used.has(parentTagId)) {
            used.add(parentTagId)
            added = true
          }
        }
      }
    }
    if (columnsOf(db, 'tags').includes('parentTagId')) {
      const parentOf = new Map(db.prepare('SELECT id, parentTagId FROM tags').all().map(row => [row.id, row.parentTagId]))
      for (let id of [...used]) {
        while (parentOf.get(id) !== null && parentOf.get(id) !== undefined && !used.has(parentOf.get(id))) {
          id = parentOf.get(id)
          used.add(id)
        }
      }
    }
    const tagsHaveMeta = columnsOf(db, 'tags').includes('metaId')
    const categoriesWithTags = tagsHaveMeta
      ? new Set(db.prepare('SELECT DISTINCT metaId FROM tags WHERE metaId IS NOT NULL').all().map(row => row.metaId))
      : new Set()
    const deleteTag = db.prepare('DELETE FROM tags WHERE id = ?')
    for (const tag of db.prepare('SELECT id, name FROM tags').all()) {
      if (used.has(tag.id) && !String(tag.name).startsWith(DEMO_TRASH_TAG_PREFIX)) continue
      result.tags += deleteTag.run(tag.id).changes
    }
    clearOrphans(db, 'tagId', 'tags')
    clearOrphans(db, 'parentTagId', 'tags', ['tags'])

    // A category that held only cut tags (cast of a removed show, say) would sit empty in the sidebar.
    if (tagsHaveMeta && tableExists(db, 'meta')) {
      const stillUsed = db.prepare('SELECT 1 FROM tags WHERE metaId = ? LIMIT 1')
      const deleteMeta = db.prepare('DELETE FROM meta WHERE id = ?')
      const keep = findDemoDefaultCategoryId(db)
      for (const metaId of categoriesWithTags) {
        if (metaId !== keep && !stillUsed.get(metaId)) result.categories += deleteMeta.run(metaId).changes
      }
      if (result.categories) clearOrphans(db, 'metaId', 'meta')
    }

    // Folder filters name the owner's folders (and whatever was cut); a saved filter built on one goes too.
    if (tableExists(db, 'filterRows')) {
      if (tableExists(db, 'savedFilters') && tableExists(db, 'filterRowsInSavedFilters')) {
        clear(db, 'savedFilters', `WHERE id IN (SELECT f.filterId FROM filterRowsInSavedFilters f
          JOIN filterRows r ON r.id = f.rowId WHERE r.param = 'path')`)
      }
      clear(db, 'filterRows', "WHERE param = 'path'")
      clear(db, 'filterRowsInSavedFilters', 'WHERE rowId NOT IN (SELECT id FROM filterRows)')
    }
    if (tableExists(db, 'playlists') && tableExists(db, 'mediaInPlaylists')) {
      clear(db, 'playlists', 'WHERE id NOT IN (SELECT playlistId FROM mediaInPlaylists)')
    }

    result.keptMedia = db.prepare('SELECT COUNT(*) AS n FROM media').get().n
    result.keptTags = db.prepare('SELECT COUNT(*) AS n FROM tags').get().n
  })()

  db.exec('VACUUM')
  return result
}
