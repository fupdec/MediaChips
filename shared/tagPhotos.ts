/** Extra photos of a tag (typically a performer), on top of the fixed main/alt/avatar slots. */

/** Longest edge kept on disk; larger uploads are downscaled, smaller ones are kept as is. */
export const TAG_PHOTO_MAX_EDGE = 1600

/** Most photos of a tag offered as face references (main/alt images come first; the rest is scanned only until enough good ones are found). */
export const FACE_REFERENCE_PHOTOS_MAX = 12

/** Photos of one tag whose 64-bit average hashes differ by at most this many bits count as the same picture. */
export const TAG_PHOTO_DUPLICATE_MAX_DISTANCE = 2

/** Per-tag cap so a bad scraper response cannot fill the disk. */
export const TAG_PHOTOS_MAX_PER_TAG = 200

/** Folder (relative to the library data folder) holding `<photoId>.jpg`; the id is global, so merging tags moves no files. */
export const TAG_PHOTOS_FOLDER = 'media/tag-photos'

/** `library` = made from an image that is already in the library. */
export const TAG_PHOTO_SOURCES = ['upload', 'url', 'scraper', 'import', 'library'] as const
export type TagPhotoSource = (typeof TAG_PHOTO_SOURCES)[number]

export interface PhotoAttribution {
  provider: 'openverse'
  identifier: string
  creator: string
  creatorUrl: string | null
  sourceUrl: string
  license: string
  licenseUrl: string
  attribution: string
}

export interface OpenverseImage {
  id: string
  title: string
  thumbnail: string
  /** Shown when the Openverse preview fails (it often does for Wikimedia images). */
  fallbackThumbnail: string | null
  attribution: PhotoAttribution
}

export interface TagPhoto {
  id: number
  tagId: number
  sortOrder: number
  source: TagPhotoSource
  width: number
  height: number
  favorite: boolean
  caption: string | null
  /** Year the picture was taken (shows how a performer looked over time). */
  year: number | null
  /** Library image this photo was made from, if any. */
  sourceMediaId: number | null
  attribution?: PhotoAttribution | null
  createdAt: string
}

export const TAG_PHOTO_CAPTION_MAX = 300
export const TAG_PHOTO_MIN_YEAR = 1900

/** Trimmed caption, or null when empty; longer text is cut. */
export function normalizeTagPhotoCaption(value: unknown): string | null {
  if (typeof value !== 'string') return null
  const text = value.trim().slice(0, TAG_PHOTO_CAPTION_MAX)
  return text || null
}

/** A plausible year as an integer, otherwise null. */
export function normalizeTagPhotoYear(value: unknown, now: Date = new Date()): number | null {
  if (value === null || value === undefined || value === '') return null
  const year = Number(value)
  if (!Number.isInteger(year)) return null
  return year >= TAG_PHOTO_MIN_YEAR && year <= now.getFullYear() + 1 ? year : null
}

/** "2019 · Cannes" style label of a photo, or '' when it has neither year nor caption. */
export function tagPhotoLabel(photo: {year: number | null; caption: string | null}): string {
  return [photo.year, photo.caption].filter(Boolean).join(' · ')
}

/** Stable order with favorites first; the relative order inside each group is kept. */
export function favoritesFirst<T extends {favorite: boolean}>(photos: readonly T[]): T[] {
  return [...photos.filter((photo) => photo.favorite), ...photos.filter((photo) => !photo.favorite)]
}

/**
 * Drops the photo the shown cover image was made from, so a gallery that starts with the cover
 * doesn't show the same picture twice.
 */
export function withoutCoverPhoto<T extends {id: number}>(photos: readonly T[], coverPhotoId: number | null): T[] {
  if (coverPhotoId == null) return [...photos]
  return photos.filter((photo) => photo.id !== coverPhotoId)
}

export function tagPhotoRelativePath(photoId: number): string {
  return `${TAG_PHOTOS_FOLDER}/${photoId}.jpg`
}

/** Fits the longest edge into `maxEdge`, never enlarges. */
export function fitTagPhotoSize(
  width: number,
  height: number,
  maxEdge: number = TAG_PHOTO_MAX_EDGE,
): {width: number; height: number} {
  if (!(width > 0) || !(height > 0)) return {width: 0, height: 0}
  const longest = Math.max(width, height)
  if (longest <= maxEdge) return {width: Math.round(width), height: Math.round(height)}
  const scale = maxEdge / longest
  return {
    width: Math.max(1, Math.round(width * scale)),
    height: Math.max(1, Math.round(height * scale)),
  }
}

/** Photos shown in the hover slideshow of a tag card. */
export const CARD_SLIDESHOW_MAX_PHOTOS = 8
/** A photo whose shape differs from the card's by more than this factor would be cropped too hard. */
export const CARD_SLIDESHOW_MAX_STRETCH = 1.8

/**
 * Photos for the hover slideshow of a tag card: favorites first, and only those whose shape suits
 * the card (a wide photo on a portrait card would lose most of the picture). When none suits, all
 * photos are used so a performer with only odd-shaped photos still gets a slideshow.
 */
export function pickCardSlideshowPhotos<T extends {favorite: boolean; width: number; height: number}>(
  photos: readonly T[],
  cardRatio: number | null | undefined,
  limit: number = CARD_SLIDESHOW_MAX_PHOTOS,
): T[] {
  const ratio = Number(cardRatio)
  const limitLog = Math.log(CARD_SLIDESHOW_MAX_STRETCH)
  const fits = (photo: T) =>
    !(ratio > 0) || !(photo.width > 0 && photo.height > 0)
    || Math.abs(Math.log(photo.width / photo.height / ratio)) <= limitLog
  const fitting = photos.filter(fits)
  return favoritesFirst(fitting.length ? fitting : photos).slice(0, Math.max(limit, 0))
}
