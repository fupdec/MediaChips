import fs from 'fs'
import path from 'path'
import {
  fitTagPhotoSize,
  normalizeTagPhotoCaption,
  normalizeTagPhotoYear,
  tagPhotoRelativePath,
  TAG_PHOTO_DUPLICATE_MAX_DISTANCE,
  TAG_PHOTOS_MAX_PER_TAG,
  type TagPhotoSource,
  type PhotoAttribution,
} from '../../shared/tagPhotos'
import {createTagPhotosRepository, type TagPhotoPatch, type TagPhotoRow} from '../db/repositories/tagPhotos'
import {isRemoteMediaPath} from '../../shared/remoteMedia'
import {createTagsRepository} from '../db/repositories/tags'
import {createTagImageSlotsRepository, toTagImageSlotInfo} from '../db/repositories/tagImageSlots'
import type {ApiDb} from '../types/db'
import {getImageMetadataFromBuffer, processAndSaveImage} from './imageMedia'
import {downloadRemoteImage} from './remoteImageDownload'
import {computeAHashHex} from './visualHash'
import {hammingDistanceHex} from './visualHashSimilarity'

const MAX_UPLOAD_BYTES = 25 * 1024 * 1024

export class TagPhotoError extends Error {
  constructor(
    message: string,
    readonly status = 400,
    readonly code?: 'duplicate' | 'limit',
    /** For `duplicate`: the photo that is the same picture. */
    readonly duplicateOfPhotoId?: number,
  ) {
    super(message)
    this.name = 'TagPhotoError'
  }
}

export interface AddTagPhotoInput {
  /** Remote image to download. */
  url?: string | null
  /** Base64 payload, with or without a `data:image/...;base64,` prefix. */
  image?: string | null
  attribution?: PhotoAttribution | null
  source?: TagPhotoSource
  caption?: string | null
  year?: number | null
  favorite?: boolean
  /** Set when the image comes from the library, so the same image is not added twice. */
  sourceMediaId?: number | null
}

/** The file for a photo; built from the numeric id only, so it cannot leave the folder. */
export function tagPhotoFilePath(dbPath: string, photoId: number): string {
  return path.join(dbPath, ...tagPhotoRelativePath(Math.trunc(photoId)).split('/'))
}

function decodeBase64Image(value: string): Buffer {
  const payload = value.replace(/^data:[^;,]*;base64,/i, '').trim()
  const buffer = Buffer.from(payload, 'base64')
  if (!buffer.length) throw new TagPhotoError('The image is empty.')
  return buffer
}

async function readSource(input: AddTagPhotoInput): Promise<Buffer> {
  const url = typeof input.url === 'string' ? input.url.trim() : ''
  let buffer: Buffer
  if (url) {
    buffer = await downloadRemoteImage(url)
  } else if (typeof input.image === 'string' && input.image.trim()) {
    buffer = decodeBase64Image(input.image)
  } else {
    throw new TagPhotoError('Provide an image or a URL.')
  }
  if (buffer.length > MAX_UPLOAD_BYTES) throw new TagPhotoError('The image is too large.', 413)
  return buffer
}

export async function hashQuietly(filePath: string): Promise<string | null> {
  try {
    return await computeAHashHex(filePath)
  } catch {
    // Not being able to hash must never block adding a photo.
    return null
  }
}

/** The other photo of the tag that looks like the same picture. Older photos are hashed on first use. */
export async function findDuplicatePhoto(
  db: ApiDb,
  repo: ReturnType<typeof createTagPhotosRepository>,
  tagId: number,
  photoId: number | null,
  hash: string,
): Promise<TagPhotoRow | undefined> {
  for (const other of repo.listByTagId(tagId)) {
    if (other.id === photoId) continue
    let otherHash = other.phash
    if (!otherHash && db.path) {
      otherHash = await hashQuietly(tagPhotoFilePath(db.path, other.id))
      if (otherHash) repo.setPhash(other.id, otherHash)
    }
    if (otherHash && hammingDistanceHex(hash, otherHash) <= TAG_PHOTO_DUPLICATE_MAX_DISTANCE) return other
  }
  return undefined
}

export async function addTagPhoto(db: ApiDb, tagId: number, input: AddTagPhotoInput): Promise<TagPhotoRow> {
  const dbPath = db.path
  if (!dbPath) throw new TagPhotoError('Library path is not available.', 500)
  if (!createTagsRepository(db.drizzle, db.sqlite).findById(tagId)) {
    throw new TagPhotoError('Tag not found.', 404)
  }

  const repo = createTagPhotosRepository(db.drizzle)
  if (repo.countByTagId(tagId) >= TAG_PHOTOS_MAX_PER_TAG) {
    throw new TagPhotoError(`A tag can hold at most ${TAG_PHOTOS_MAX_PER_TAG} photos.`, 409, 'limit')
  }

  const buffer = await readSource(input)
  const meta = await getImageMetadataFromBuffer(buffer)
  const size = fitTagPhotoSize(Number(meta?.width), Number(meta?.height))
  if (!size.width || !size.height) throw new TagPhotoError('The file is not a readable image.')

  const row = repo.insert({
    tagId,
    source: input.source ?? (input.url ? 'url' : 'upload'),
    width: size.width,
    height: size.height,
    attribution: input.attribution ?? null,
    caption: normalizeTagPhotoCaption(input.caption),
    year: normalizeTagPhotoYear(input.year),
    favorite: input.favorite === true,
    sourceMediaId: input.sourceMediaId ?? null,
  })
  try {
    await processAndSaveImage({
      buffer,
      outputPath: tagPhotoFilePath(dbPath, row.id),
      sizes: size,
    })
  } catch (error) {
    repo.delete(tagId, row.id)
    throw error
  }

  const hash = await hashQuietly(tagPhotoFilePath(dbPath, row.id))
  if (hash) {
    const duplicate = await findDuplicatePhoto(db, repo, tagId, row.id, hash)
    if (duplicate) {
      repo.delete(tagId, row.id)
      unlinkQuietly(tagPhotoFilePath(dbPath, row.id))
      throw new TagPhotoError('This picture is already one of the photos.', 422, 'duplicate', duplicate.id)
    }
    repo.setPhash(row.id, hash)
    return {...row, phash: hash}
  }
  return row
}

export interface AddFromLibraryResult {
  added: TagPhotoRow[]
  /** Already photos of this tag, so left out. */
  duplicates: number
  /** Not a local readable image (remote, missing, in the trash or not an image). */
  skipped: number
  /** The per-tag limit was reached before every image was added. */
  limitReached: boolean
}

/** Makes photos of a tag from images that are already in the library (copies, the originals stay). */
export async function addTagPhotosFromLibrary(
  db: ApiDb,
  tagId: number,
  mediaIds: number[],
): Promise<AddFromLibraryResult> {
  if (!createTagsRepository(db.drizzle, db.sqlite).findById(tagId)) {
    throw new TagPhotoError('Tag not found.', 404)
  }
  const repo = createTagPhotosRepository(db.drizzle)
  const result: AddFromLibraryResult = {added: [], duplicates: 0, skipped: 0, limitReached: false}
  const known = new Set(repo.listSourceMediaIds(tagId))
  const lookup = db.sqlite.prepare(`
    SELECT m.path AS path FROM media m
    JOIN mediaTypes mt ON mt.id = m.mediaTypeId
    WHERE m.id = ? AND (m.deletedAt IS NULL OR m.deletedAt = '') AND lower(mt.type) = 'image'
  `)

  for (const mediaId of [...new Set(mediaIds)]) {
    if (known.has(mediaId)) {
      result.duplicates += 1
      continue
    }
    if (repo.countByTagId(tagId) >= TAG_PHOTOS_MAX_PER_TAG) {
      result.limitReached = true
      break
    }
    const row = lookup.get(mediaId) as {path: string} | undefined
    if (!row?.path || isRemoteMediaPath(row.path) || !fs.existsSync(row.path)) {
      result.skipped += 1
      continue
    }
    try {
      const stat = fs.statSync(row.path)
      if (!stat.isFile() || stat.size > MAX_UPLOAD_BYTES) {
        result.skipped += 1
        continue
      }
      const photo = await addTagPhoto(db, tagId, {
        image: fs.readFileSync(row.path).toString('base64'),
        source: 'library',
        sourceMediaId: mediaId,
      })
      known.add(mediaId)
      result.added.push(photo)
    } catch (error) {
      if ((error as TagPhotoError).code === 'duplicate') result.duplicates += 1
      else result.skipped += 1
    }
  }
  return result
}

/** Edits the details of a photo; returns undefined when it is not a photo of this tag. */
export function updateTagPhoto(
  db: ApiDb,
  tagId: number,
  photoId: number,
  input: {favorite?: unknown; caption?: unknown; year?: unknown},
): TagPhotoRow | undefined {
  const patch: TagPhotoPatch = {}
  if (input.favorite !== undefined) patch.favorite = input.favorite === true
  if (input.caption !== undefined) patch.caption = normalizeTagPhotoCaption(input.caption)
  if (input.year !== undefined) patch.year = normalizeTagPhotoYear(input.year)
  return createTagPhotosRepository(db.drizzle).update(tagId, photoId, patch)
}

function unlinkQuietly(filePath: string) {
  try {
    fs.unlinkSync(filePath)
  } catch {
    // Already gone or locked; the row is what matters.
  }
}

export function deleteTagPhoto(db: ApiDb, tagId: number, photoId: number): boolean {
  const repo = createTagPhotosRepository(db.drizzle)
  if (!repo.delete(tagId, photoId)) return false
  if (db.path) unlinkQuietly(tagPhotoFilePath(db.path, photoId))
  return true
}

/** Unlinks every photo file of a tag. Call before the tag row is removed (rows cascade). */
export function removeTagPhotoFiles(db: ApiDb, tagId: number): number {
  if (!db.path) return 0
  const rows = createTagPhotosRepository(db.drizzle).listByTagId(tagId)
  for (const row of rows) unlinkQuietly(tagPhotoFilePath(db.path, row.id))
  return rows.length
}

/** Copies a tag's photos (rows and files) onto another tag, keeping their order. */
export function copyTagPhotos(db: ApiDb, fromTagId: number, toTagId: number): number {
  const dbPath = db.path
  if (!dbPath) return 0
  const repo = createTagPhotosRepository(db.drizzle)
  let copied = 0
  const idMap = new Map<number, number>()
  for (const photo of repo.listByTagId(fromTagId)) {
    const source = tagPhotoFilePath(dbPath, photo.id)
    if (!fs.existsSync(source)) continue
    const row = repo.insert({
      tagId: toTagId,
      source: photo.source as TagPhotoSource,
      width: photo.width,
      height: photo.height,
      favorite: photo.favorite,
      caption: photo.caption,
      year: photo.year,
      sourceMediaId: photo.sourceMediaId,
      phash: photo.phash,
      attribution: photo.attribution,
    }, photo.createdAt)
    try {
      fs.copyFileSync(source, tagPhotoFilePath(dbPath, row.id))
      idMap.set(photo.id, row.id)
      copied += 1
    } catch {
      repo.delete(toTagId, row.id)
    }
  }
  // The main image, avatar and header of the copy point at the copied photos.
  const slotRepo = createTagImageSlotsRepository(db.drizzle)
  for (const row of slotRepo.listByTagId(fromTagId)) {
    const info = toTagImageSlotInfo(row)
    slotRepo.upsert(toTagId, info.slot, info.photoId == null ? null : (idMap.get(info.photoId) ?? null), info.crop)
  }
  return copied
}
