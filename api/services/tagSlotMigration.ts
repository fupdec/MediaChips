import fs from 'fs'
import path from 'path'
import {fitTagPhotoSize} from '../../shared/tagPhotos'
import {createSettingsRepository} from '../db/repositories/settings'
import {createTagImageSlotsRepository} from '../db/repositories/tagImageSlots'
import {createTagPhotosRepository} from '../db/repositories/tagPhotos'
import type {ApiDb} from '../types/db'
import {parseBooleanSetting} from '../utils/parseBooleanSetting'
import {getImageMetadataFromBuffer} from './imageMedia'
import {runLibraryBackgroundTask} from './libraryMaintenance'
import {findDuplicatePhoto, hashQuietly, tagPhotoFilePath} from './tagPhotos'

export const TAG_SLOTS_MIGRATED_SETTING = 'migrations.tagSlotsToPhotos'

/** Older fixed slots, in the order they were shown. `main` stays as the rendered cover. */
const LEGACY_SLOTS = ['main', 'alt', 'custom1', 'custom2'] as const
type LegacySlot = (typeof LEGACY_SLOTS)[number]

const FILE_PATTERN = /^(\d+)_(main|alt|custom1|custom2)\.jpe?g$/i

export interface TagSlotMigrationResult {
  /** Tags that had at least one old image. */
  tags: number
  /** Photos created from old images. */
  imported: number
  /** Old images that already were photos of the tag (same picture), so nothing was created. */
  matched: number
  /** Old alt/extra files removed after their content became a photo. */
  removed: number
  failed: number
}

function listLegacyFiles(metaDir: string): Map<number, Partial<Record<LegacySlot, string>>> {
  const byTag = new Map<number, Partial<Record<LegacySlot, string>>>()
  let names: string[]
  try {
    names = fs.readdirSync(metaDir)
  } catch {
    return byTag
  }
  for (const name of names) {
    const match = FILE_PATTERN.exec(name)
    if (!match) continue
    const tagId = Number(match[1])
    const entry = byTag.get(tagId) ?? {}
    entry[match[2].toLowerCase() as LegacySlot] = path.join(metaDir, name)
    byTag.set(tagId, entry)
  }
  return byTag
}

/** Same as `listLegacyFiles` for one tag, without reading the whole folder. */
function listLegacyFilesOfTag(metaDir: string, tagId: number): Map<number, Partial<Record<LegacySlot, string>>> {
  const entry: Partial<Record<LegacySlot, string>> = {}
  for (const slot of LEGACY_SLOTS) {
    const file = path.join(metaDir, `${tagId}_${slot}.jpg`)
    if (fs.existsSync(file)) entry[slot] = file
  }
  return Object.keys(entry).length ? new Map([[tagId, entry]]) : new Map()
}

/**
 * Turns the old fixed images of tags into photos: `alt`, `custom1` and `custom2` become photos
 * (the file is copied byte for byte and only then removed), `main` is linked to the photo it
 * shows, or imported as a photo when none matches. Nothing is removed unless its content is
 * already a photo, and running it again is harmless.
 */
export async function migrateTagSlotsToPhotos(db: ApiDb, onlyTagId?: number): Promise<TagSlotMigrationResult> {
  const result: TagSlotMigrationResult = {tags: 0, imported: 0, matched: 0, removed: 0, failed: 0}
  const dbPath = db.path
  if (!dbPath) return result

  const photoRepo = createTagPhotosRepository(db.drizzle)
  const slotRepo = createTagImageSlotsRepository(db.drizzle)
  const tagMeta = (onlyTagId != null
    ? db.sqlite.prepare('SELECT id, metaId FROM tags WHERE metaId IS NOT NULL AND id = ?').all(onlyTagId)
    : db.sqlite.prepare('SELECT id, metaId FROM tags WHERE metaId IS NOT NULL').all()) as
    Array<{id: number; metaId: number}>
  const metaOf = new Map(tagMeta.map((row) => [row.id, row.metaId]))
  const metaIds = [...new Set(tagMeta.map((row) => row.metaId))]

  for (const metaId of onlyTagId != null ? [metaOf.get(onlyTagId)].filter((id): id is number => id != null) : metaIds) {
    const metaDir = path.join(dbPath, 'meta', String(metaId))
    const files = onlyTagId != null
      ? listLegacyFilesOfTag(metaDir, onlyTagId)
      : listLegacyFiles(metaDir)
    for (const [tagId, entry] of files) {
      if (onlyTagId != null && tagId !== onlyTagId) continue
      if (metaOf.get(tagId) !== metaId) continue

      const pending = LEGACY_SLOTS.filter((slot) => {
        if (!entry[slot]) return false
        // A cover that is already linked needs nothing.
        return slot !== 'main' || !slotRepo.find(tagId, 'main')
      })
      if (!pending.length) continue
      result.tags += 1

      const migratedIds: number[] = []
      for (const slot of pending) {
        const file = entry[slot]!
        try {
          const buffer = fs.readFileSync(file)
          const hash = await hashQuietly(file)
          const duplicate = hash ? await findDuplicatePhoto(db, photoRepo, tagId, null, hash) : undefined
          let photoId: number
          if (duplicate) {
            photoId = duplicate.id
            result.matched += 1
          } else {
            const info = await getImageMetadataFromBuffer(buffer)
            const size = fitTagPhotoSize(Number(info?.width), Number(info?.height))
            if (!size.width || !size.height) throw new Error('unreadable image')
            const row = photoRepo.insert({tagId, source: 'import', width: size.width, height: size.height, phash: hash})
            try {
              fs.mkdirSync(path.dirname(tagPhotoFilePath(dbPath, row.id)), {recursive: true})
              fs.copyFileSync(file, tagPhotoFilePath(dbPath, row.id))
              if (fs.statSync(tagPhotoFilePath(dbPath, row.id)).size !== buffer.length) throw new Error('copy is incomplete')
            } catch (error) {
              photoRepo.delete(tagId, row.id)
              throw error
            }
            photoId = row.id
            result.imported += 1
          }
          migratedIds.push(photoId)

          if (slot === 'main') {
            slotRepo.upsert(tagId, 'main', photoId, null)
          } else {
            fs.unlinkSync(file)
            result.removed += 1
          }
        } catch {
          result.failed += 1
        }
      }
      // The old images keep their place in front of the photos that were added later.
      if (migratedIds.length) photoRepo.reorder(tagId, [...new Set(migratedIds)])
    }
  }
  return result
}

export function isTagSlotMigrationDone(db: ApiDb): boolean {
  return parseBooleanSetting(createSettingsRepository(db.drizzle).findByOption(TAG_SLOTS_MIGRATED_SETTING)?.value)
}

export async function runTagSlotMigration(db: ApiDb): Promise<TagSlotMigrationResult | null> {
  if (isTagSlotMigrationDone(db)) return null
  const result = await migrateTagSlotsToPhotos(db)
  // Failed files stay where they are and are tried again on the next start.
  if (!result.failed) createSettingsRepository(db.drizzle).upsertByOption(TAG_SLOTS_MIGRATED_SETTING, '1')
  if (result.imported || result.matched) {
    console.log(`Tag images moved to photos: ${result.imported} added, ${result.matched} already there`)
  }
  return result
}

const pendingTimers = new Map<string, NodeJS.Timeout>()

export function scheduleTagSlotMigration(db: ApiDb, delayMs = 4000): void {
  const dbPath = db.path
  if (!dbPath || isTagSlotMigrationDone(db) || pendingTimers.has(dbPath)) return
  const timer = setTimeout(() => {
    pendingTimers.delete(dbPath)
    void runLibraryBackgroundTask(() => runTagSlotMigration(db)).catch((error: unknown) => {
      console.warn('Moving tag images to photos failed:', error)
    })
  }, delayMs)
  pendingTimers.set(dbPath, timer)
  if (typeof timer.unref === 'function') timer.unref()
}
