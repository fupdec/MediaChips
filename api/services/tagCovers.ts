import fs from 'fs'
import path from 'path'
import {
  resolveCropRect,
  slotAspectRatio,
  slotOutputSize,
  tagImageSlotFileName,
  type TagCrop,
  type TagImageSlot,
  type TagImageSlotInfo,
} from '../../shared/tagCover'
import {createTagImageSlotsRepository, toTagImageSlotInfo} from '../db/repositories/tagImageSlots'
import {createTagPhotosRepository} from '../db/repositories/tagPhotos'
import {createTagsRepository} from '../db/repositories/tags'
import type {ApiDb} from '../types/db'
import {cropAndSaveImage} from './imageMedia'
import {addTagPhoto, TagPhotoError, tagPhotoFilePath, type AddTagPhotoInput} from './tagPhotos'

export class TagCoverError extends Error {
  constructor(message: string, readonly status = 400) {
    super(message)
    this.name = 'TagCoverError'
  }
}

/** Folder and card shape of the tag's category; the rendered slot files live in that folder. */
function readTagLayout(db: ApiDb, tagId: number): {metaId: number; cardAspectRatio: number | null} {
  const tag = createTagsRepository(db.drizzle, db.sqlite).findById(tagId)
  if (!tag) throw new TagCoverError('Tag not found.', 404)
  const metaId = Number(tag.metaId)
  if (!Number.isInteger(metaId) || metaId <= 0) throw new TagCoverError('The tag has no category.')
  const row = db.sqlite.prepare('SELECT imageAspectRatio FROM meta WHERE id = ?').get(metaId) as
    {imageAspectRatio: number | null} | undefined
  return {metaId, cardAspectRatio: row?.imageAspectRatio ?? null}
}

/** Where the rendered image of a slot is stored. */
export function tagImageSlotFilePath(dbPath: string, metaId: number, tagId: number, slot: TagImageSlot): string {
  return path.join(dbPath, 'meta', String(Math.trunc(metaId)), tagImageSlotFileName(tagId, slot))
}

async function renderSlot(
  db: ApiDb,
  tagId: number,
  slot: TagImageSlot,
  photo: {id: number; width: number; height: number},
  crop: TagCrop | null,
): Promise<void> {
  const dbPath = db.path
  if (!dbPath) throw new TagCoverError('Library path is not available.', 500)
  const {metaId, cardAspectRatio} = readTagLayout(db, tagId)
  const source = tagPhotoFilePath(dbPath, photo.id)
  if (!fs.existsSync(source)) throw new TagCoverError('The photo file is missing.', 404)

  const ratio = slotAspectRatio(slot, cardAspectRatio)
  await cropAndSaveImage({
    buffer: fs.readFileSync(source),
    outputPath: tagImageSlotFilePath(dbPath, metaId, tagId, slot),
    rect: resolveCropRect(photo.width, photo.height, ratio, crop),
    size: slotOutputSize(slot, ratio),
  })
}

/** Makes the main image, avatar or header of a tag from one of its photos. */
export async function setTagImageFromPhoto(
  db: ApiDb,
  tagId: number,
  slot: TagImageSlot,
  photoId: number,
  crop: TagCrop | null = null,
): Promise<TagImageSlotInfo> {
  const photo = createTagPhotosRepository(db.drizzle).findById(tagId, photoId)
  if (!photo) throw new TagCoverError('Photo not found.', 404)
  await renderSlot(db, tagId, slot, photo, crop)
  return toTagImageSlotInfo(createTagImageSlotsRepository(db.drizzle).upsert(tagId, slot, photoId, crop))
}

/**
 * Adds a picture (file or URL) to the tag's photos and makes the slot from it. A picture that
 * already is one of the photos is reused instead of refused.
 */
export async function setTagImageFromSource(
  db: ApiDb,
  tagId: number,
  slot: TagImageSlot,
  input: AddTagPhotoInput,
  crop: TagCrop | null = null,
): Promise<{slot: TagImageSlotInfo; photoId: number; created: boolean}> {
  let photoId: number
  let created = true
  try {
    photoId = (await addTagPhoto(db, tagId, input)).id
  } catch (error) {
    if (!(error instanceof TagPhotoError) || error.code !== 'duplicate' || !error.duplicateOfPhotoId) throw error
    photoId = error.duplicateOfPhotoId
    created = false
  }
  return {slot: await setTagImageFromPhoto(db, tagId, slot, photoId, crop), photoId, created}
}

/** Removes the main image, avatar or header (the photo it came from stays). */
export function clearTagImageSlot(db: ApiDb, tagId: number, slot: TagImageSlot): void {
  const {metaId} = readTagLayout(db, tagId)
  createTagImageSlotsRepository(db.drizzle).delete(tagId, slot)
  if (!db.path) return
  try {
    fs.unlinkSync(tagImageSlotFilePath(db.path, metaId, tagId, slot))
  } catch {
    // Already gone.
  }
}

export function listTagImageSlots(db: ApiDb, tagId: number): TagImageSlotInfo[] {
  return createTagImageSlotsRepository(db.drizzle).listByTagId(tagId).map(toTagImageSlotInfo)
}

/**
 * Renders every slot that is made from a photo again, e.g. after the category's card shape
 * changed. Slots without a photo keep their file. Returns how many were rendered.
 */
export async function rerenderCategorySlots(db: ApiDb, metaId: number, slots: TagImageSlot[] = ['main']): Promise<number> {
  const rows = db.sqlite.prepare(`
    SELECT s.tagId AS tagId, s.slot AS slot FROM tagImageSlots s
    JOIN tags t ON t.id = s.tagId
    WHERE t.metaId = ? AND s.photoId IS NOT NULL
  `).all(metaId) as Array<{tagId: number; slot: string}>
  const slotRepo = createTagImageSlotsRepository(db.drizzle)
  const photoRepo = createTagPhotosRepository(db.drizzle)
  let done = 0
  for (const row of rows) {
    if (!(slots as string[]).includes(row.slot)) continue
    const info = slotRepo.find(row.tagId, row.slot as TagImageSlot)
    const photo = info?.photoId == null ? undefined : photoRepo.findById(row.tagId, info.photoId)
    if (!info || !photo) continue
    try {
      await renderSlot(db, row.tagId, row.slot as TagImageSlot, photo, toTagImageSlotInfo(info).crop)
      done += 1
    } catch {
      // A missing photo file keeps the old rendered image.
    }
  }
  return done
}
