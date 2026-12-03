import fs from 'node:fs'
import path from 'node:path'
import type {ApiDb} from '../types/db'
import {runLibraryBackgroundTask} from './libraryMaintenance'
import {MIGRATED_LEGACY_DIR} from './tagSlotMigration'

/**
 * Tag images live in `meta/<categoryId>/<tagId>_<slot>.<ext>`. When tags change category (a merge
 * or a move) the database is updated in one transaction and the files follow afterwards, so a
 * crash in between leaves files in the old folder. Nothing here deletes an image: files that
 * would clash, and whatever else a merged category's folder held (its `.migrated/` set-asides,
 * pictures of tags that were merged away), are kept under `.migrated/` of the folder they go to.
 */

const TAG_FILE = /^(\d+)_.+\.(jpe?g|png|webp)$/i

function tagIdOf(name: string): number | null {
  const match = TAG_FILE.exec(name)
  return match ? Number(match[1]) : null
}

function freeName(dir: string, name: string): string {
  const target = path.join(dir, name)
  return fs.existsSync(target) ? path.join(dir, `${Date.now()}-${name}`) : target
}

/** Moves a file or folder into `dir/.migrated/<sub>`, never over an existing entry. */
function setAside(entry: string, dir: string, sub?: string) {
  const aside = sub ? path.join(dir, MIGRATED_LEGACY_DIR, sub) : path.join(dir, MIGRATED_LEGACY_DIR)
  fs.mkdirSync(aside, {recursive: true})
  fs.renameSync(entry, freeName(aside, path.basename(entry)))
}

/** Moves a tag image into its category folder; an existing file of that name is kept, ours is set aside. */
function moveTagFile(file: string, dir: string) {
  fs.mkdirSync(dir, {recursive: true})
  const target = path.join(dir, path.basename(file))
  if (fs.existsSync(target)) setAside(file, dir)
  else fs.renameSync(file, target)
}

function removeIfEmpty(dir: string) {
  try {
    if (fs.readdirSync(dir).length === 0) fs.rmdirSync(dir)
  } catch {
    // Gone already, or something was added meanwhile: leave it.
  }
}

/**
 * After a category merge is committed: images of the tags that now belong to the survivor go to
 * its folder; everything else in the merged folder is kept under the survivor's
 * `.migrated/category-<id>/`. The emptied folder is removed.
 */
export function moveMergedCategoryAssets(dbPath: string, sourceMetaId: number, survivorMetaId: number, keptTagIds: Iterable<number>): void {
  const sourceDir = path.join(dbPath, 'meta', String(sourceMetaId))
  const survivorDir = path.join(dbPath, 'meta', String(survivorMetaId))
  if (!fs.existsSync(sourceDir) || sourceMetaId === survivorMetaId) return
  const kept = new Set(keptTagIds)
  for (const entry of fs.readdirSync(sourceDir, {withFileTypes: true})) {
    const from = path.join(sourceDir, entry.name)
    const tagId = entry.isFile() ? tagIdOf(entry.name) : null
    if (tagId !== null && kept.has(tagId)) moveTagFile(from, survivorDir)
    else setAside(from, survivorDir, `category-${sourceMetaId}`)
  }
  removeIfEmpty(sourceDir)
}

/** Pictures of a tag merged into another one in the same folder: kept aside, not deleted. */
export function setAsideTagFiles(dbPath: string, metaId: number, tagId: number): void {
  const dir = path.join(dbPath, 'meta', String(metaId))
  if (!fs.existsSync(dir)) return
  for (const name of fs.readdirSync(dir)) {
    if (tagIdOf(name) === tagId && fs.statSync(path.join(dir, name)).isFile()) setAside(path.join(dir, name), dir)
  }
}

/**
 * Finishes moves a crash interrupted: an image of an existing tag found in another category's
 * folder (or in the folder of a deleted category) is moved to the tag's own folder. Images of
 * tags that no longer exist, and anything else, stay where they are. Emptied folders of deleted
 * categories are removed.
 */
export function recoverMisplacedTagAssets(dbPath: string, sqlite: ApiDb['sqlite']): number {
  const root = path.join(dbPath, 'meta')
  if (!fs.existsSync(root)) return 0
  const categories = new Set((sqlite.prepare('SELECT id FROM meta').all() as {id: number}[]).map(row => row.id))
  const tagCategory = sqlite.prepare('SELECT metaId FROM tags WHERE id = ?')
  let moved = 0
  for (const folder of fs.readdirSync(root, {withFileTypes: true})) {
    if (!folder.isDirectory() || !/^\d+$/.test(folder.name)) continue
    const folderId = Number(folder.name)
    const dir = path.join(root, folder.name)
    for (const name of fs.readdirSync(dir)) {
      const tagId = tagIdOf(name)
      if (tagId === null) continue
      const owner = (tagCategory.get(tagId) as {metaId: number | null} | undefined)?.metaId
      if (owner == null || owner === folderId || !categories.has(owner)) continue
      const file = path.join(dir, name)
      if (!fs.statSync(file).isFile()) continue
      moveTagFile(file, path.join(root, String(owner)))
      moved += 1
    }
    if (!categories.has(folderId)) removeIfEmpty(dir)
  }
  return moved
}

const pending = new Set<string>()

/** Once per opened library, a few seconds after it opens. */
export function scheduleMisplacedTagAssetRecovery(db: ApiDb, delayMs = 6000): void {
  const dbPath = db.path
  if (!dbPath || pending.has(dbPath)) return
  pending.add(dbPath)
  const timer = setTimeout(() => {
    void runLibraryBackgroundTask(() => {
      if (db.path !== dbPath) return
      const moved = recoverMisplacedTagAssets(dbPath, db.sqlite)
      if (moved) console.log('\x1b[33m%s\x1b[0m', `⚙️ Moved ${moved} tag image(s) left behind by an interrupted category change`)
    }).catch((error: unknown) => {
      console.warn('Checking tag image folders failed:', error)
    }).finally(() => pending.delete(dbPath))
  }, delayMs)
  if (typeof timer.unref === 'function') timer.unref()
}
