import type {MediaItem, MediaType, Meta} from '@/types/stores'
import {COMIC_CARD_ASPECT, getMediaAspectRatio} from '@/utils/gridLayout'
import {
  isAudioMediaType,
  isComicMediaType,
  isImageMediaType,
  isTextMediaType,
} from '@/utils/mediaType'
import {selectionPileBehindPoses, type SelectionPilePose} from '@/utils/selectionPile'

const WIDE_CARD_ASPECT = 16 / 9

/** Card preview aspect (width / height) for an inspector selection sticker. */
export function inspectorStickerAspect({
  itemType,
  view,
  tagAspectRatio,
  mediaType,
  media,
}: {
  itemType: string
  view: number
  tagAspectRatio?: number | null
  mediaType?: MediaType | null
  media?: Pick<MediaItem, 'width' | 'height'> | null
}): number {
  if (itemType === 'tag') {
    const ratio = Number(tagAspectRatio)
    return Number.isFinite(ratio) && ratio > 0 ? ratio : 1
  }

  if (isComicMediaType(mediaType ?? undefined)) return COMIC_CARD_ASPECT
  if (isAudioMediaType(mediaType ?? undefined) || isTextMediaType(mediaType ?? undefined)) return 1

  if (isImageMediaType(mediaType ?? undefined)) {
    const currentView = Number(view)
    if (currentView === 1) return WIDE_CARD_ASPECT
    if (currentView === 5 || currentView === 6) return 1
    return getMediaAspectRatio(media ?? {}, 1)
  }

  return WIDE_CARD_ASPECT
}

export function inspectorTagAspectRatio(
  meta?: Pick<Meta, 'imageAspectRatio'> | null,
): number {
  const ratio = Number(meta?.imageAspectRatio)
  return Number.isFinite(ratio) && ratio > 0 ? ratio : 1
}

/** Share of the inspector column used by one sticker; the pile itself spans the rest. */
export const INSPECTOR_STICKER_WIDTH_SHARE = 0.74

export interface InspectorStickerPileItem {
  width: number
  height: number
  left: number
  top: number
  rotate: number
  brightness: number
}

export interface InspectorStickerPileLayout {
  stickers: InspectorStickerPileItem[]
  height: number
}

const FRONT_POSE: SelectionPilePose = {rotate: 0, x: 0, y: 0, brightness: 1}

/** Axis-aligned box of a sticker after rotation around its centre. */
export function inspectorStickerRotatedBounds(
  width: number,
  height: number,
  rotateDeg: number,
): {width: number; height: number} {
  const rad = (Number(rotateDeg) || 0) * Math.PI / 180
  const cos = Math.abs(Math.cos(rad))
  const sin = Math.abs(Math.sin(rad))
  return {
    width: width * cos + height * sin,
    height: width * sin + height * cos,
  }
}

/** Size one sticker from its card aspect, without filling the whole column. */
export function inspectorStickerSize(
  aspect: number,
  maxWidth: number,
  maxHeight = 260,
): {width: number; height: number} {
  const ratio = Number.isFinite(aspect) && aspect > 0 ? aspect : WIDE_CARD_ASPECT
  const widthCap = Number.isFinite(maxWidth) && maxWidth > 0 ? maxWidth : 0
  let width = widthCap
  let height = width / ratio
  if (height > maxHeight) {
    height = maxHeight
    width = height * ratio
  }
  return {width, height}
}

// Allow for the rotated 6px blur and its downward offset.
const SHADOW_MARGIN = 12

/** Anchor the rear cards to the left, right and top edges of the fan. */
export function inspectorStickerPileLayout(
  columnWidth: number,
  aspects: number[],
  seed = 1,
): InspectorStickerPileLayout {
  const width = Number.isFinite(columnWidth) && columnWidth > 0 ? columnWidth : 0
  if (!aspects.length || !width) return {stickers: [], height: 132}

  const behind = selectionPileBehindPoses(Math.max(0, aspects.length - 1), seed)
  const poses = [...behind, FRONT_POSE]
  const available = Math.max(0, width - 2 * SHADOW_MARGIN)
  const drafted = aspects.map((aspect, index) => {
    const pose = poses[index] ?? FRONT_POSE
    const depth = aspects.length - index - 1
    const rotate = depth === 3 ? pose.rotate + 6 : pose.rotate * 1.7
    const size = inspectorStickerSize(aspect, width * INSPECTOR_STICKER_WIDTH_SHARE)
    const bounds = inspectorStickerRotatedBounds(size.width, size.height, rotate)
    return {...size, bounds, depth, rotate, brightness: pose.brightness}
  })

  const tallest = Math.max(...drafted.map(card => card.bounds.height))
  const rise = Math.min(32, tallest * 0.18)
  const pileHeight = tallest + rise
  const scale = Math.min(1, 280 / pileHeight, available / Math.max(...drafted.map(card => card.bounds.width)))
  const height = Math.max(132, Math.ceil(pileHeight * scale + 2 * SHADOW_MARGIN))
  const frontWidth = drafted[drafted.length - 1].width * scale
  const stickers = drafted.map(card => {
    const {depth, bounds, rotate, brightness} = card
    const side = depth === 1 ? -1 : depth === 2 || aspects.length === 2 ? 1 : 0
    // Keep narrow portraits overlapping even in a wide inspector.
    const spread = Math.min((available - bounds.width * scale) / 2, (frontWidth + card.width * scale) / 3)
    const centerX = width / 2 + side * spread
    // With four cards, leave the upper edge clear for the farthest one.
    const offset = depth === 0 ? rise : depth === 3 ? 0 : aspects.length === 4 ? rise * 0.8 : 0
    const centerY = (height - pileHeight * scale) / 2 + (offset + bounds.height / 2) * scale
    const cardWidth = card.width * scale
    const cardHeight = card.height * scale
    return {
      width: cardWidth,
      height: cardHeight,
      left: centerX - cardWidth / 2,
      top: centerY - cardHeight / 2,
      rotate,
      brightness,
    }
  })
  return {stickers, height}
}
