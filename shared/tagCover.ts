/**
 * Photos + Cover: a tag keeps its pictures only as photos (`tagPhotos`). The main image, the
 * avatar and the header are *derived* from a photo: a link to the photo plus a crop. The file
 * next to the tag (`meta/<metaId>/<tagId>_<slot>.jpg`) is only the rendered result that the
 * thumbnail loaders, backups and library merges keep reading.
 */
import {TAG_AVATAR_SAVE_WIDTH, TAG_HEADER_SAVE_WIDTH, TAG_IMAGE_SAVE_WIDTH} from './tagImages'

export const TAG_IMAGE_SLOTS = ['main', 'avatar', 'header'] as const
export type TagImageSlot = (typeof TAG_IMAGE_SLOTS)[number]

/** Width / height of the profile banner. */
export const TAG_HEADER_ASPECT = 2.3

/** Smallest side of a crop, as a share of the photo; guards against a crop of a few pixels. */
export const TAG_CROP_MIN_SIDE = 0.05

/** Where the crop of a tall photo sits when it is not set by hand: people are mostly in the upper part. */
export const TAG_CROP_DEFAULT_FOCUS_Y = 0.3

/** A crop as shares (0..1) of the photo's width and height. */
export interface TagCrop {
  x: number
  y: number
  w: number
  h: number
}

/**
 * The whole photo as a crop: fitted to the slot's shape it gives the largest part centred both
 * horizontally and vertically (the automatic crop instead keeps the upper part of a tall photo).
 */
export const TAG_CROP_CENTER: TagCrop = {x: 0, y: 0, w: 1, h: 1}

export interface PixelRect {
  x: number
  y: number
  w: number
  h: number
}

export interface TagImageSlotInfo {
  slot: TagImageSlot
  /** Photo the image was made from; null when that photo was deleted or the image predates photos. */
  photoId: number | null
  crop: TagCrop | null
  updatedAt: string
}

export function isTagImageSlot(value: unknown): value is TagImageSlot {
  return typeof value === 'string' && (TAG_IMAGE_SLOTS as readonly string[]).includes(value)
}

/** The valid crop, or null for anything else (missing, NaN, out of the photo, too small). */
export function normalizeTagCrop(value: unknown): TagCrop | null {
  if (!value || typeof value !== 'object') return null
  const {x, y, w, h} = value as Record<string, unknown>
  const nums = [x, y, w, h].map((n) => (typeof n === 'number' ? n : Number.NaN))
  if (nums.some((n) => !Number.isFinite(n))) return null
  const [cx, cy, cw, ch] = nums
  if (cw < TAG_CROP_MIN_SIDE || ch < TAG_CROP_MIN_SIDE) return null
  const left = Math.min(Math.max(cx, 0), 1 - TAG_CROP_MIN_SIDE)
  const top = Math.min(Math.max(cy, 0), 1 - TAG_CROP_MIN_SIDE)
  return {
    x: left,
    y: top,
    w: Math.min(cw, 1 - left),
    h: Math.min(ch, 1 - top),
  }
}

/** Width / height the image of a slot must have. The avatar is always square. */
export function slotAspectRatio(slot: TagImageSlot, cardAspectRatio: number | null | undefined): number {
  if (slot === 'avatar') return 1
  if (slot === 'header') return TAG_HEADER_ASPECT
  const ratio = Number(cardAspectRatio)
  return ratio > 0 && Number.isFinite(ratio) ? ratio : 1
}

/** Pixel size of the rendered file of a slot. */
export function slotOutputSize(slot: TagImageSlot, aspectRatio: number): {width: number; height: number} {
  const width = slot === 'avatar'
    ? TAG_AVATAR_SAVE_WIDTH
    : slot === 'header' ? TAG_HEADER_SAVE_WIDTH : TAG_IMAGE_SAVE_WIDTH
  return {width, height: Math.max(1, Math.round(width / aspectRatio))}
}

/**
 * The part of a photo to render for a slot, in pixels, with exactly the slot's shape.
 * A crop set by hand is fitted to the shape around its centre; without one the photo is
 * cut as little as possible, keeping the upper part of a tall photo.
 */
export function resolveCropRect(
  photoWidth: number,
  photoHeight: number,
  aspectRatio: number,
  crop: TagCrop | null = null,
): PixelRect {
  const width = Math.max(1, Math.floor(photoWidth))
  const height = Math.max(1, Math.floor(photoHeight))
  const ratio = aspectRatio > 0 && Number.isFinite(aspectRatio) ? aspectRatio : 1

  let box = crop
    ? {x: crop.x * width, y: crop.y * height, w: crop.w * width, h: crop.h * height}
    : {x: 0, y: 0, w: width, h: height}

  // Fit the box to the target shape around its centre.
  let w = box.w
  let h = box.h
  if (w / h > ratio) w = h * ratio
  else h = w / ratio
  const centerX = box.x + box.w / 2
  let x = crop ? centerX - w / 2 : box.x + (box.w - w) / 2
  let y = crop ? box.y + (box.h - h) / 2 : box.y + (box.h - h) * TAG_CROP_DEFAULT_FOCUS_Y
  box = {x, y, w, h}

  x = Math.min(Math.max(Math.floor(box.x), 0), width - 1)
  y = Math.min(Math.max(Math.floor(box.y), 0), height - 1)
  return {
    x,
    y,
    w: Math.max(1, Math.min(Math.floor(box.w), width - x)),
    h: Math.max(1, Math.min(Math.floor(box.h), height - y)),
  }
}

/** File name of a slot's rendered image inside the meta folder. */
export function tagImageSlotFileName(tagId: number, slot: TagImageSlot): string {
  return `${Math.trunc(tagId)}_${slot}.jpg`
}
