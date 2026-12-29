import type {MediaItem, MediaType, Meta} from '@/types/stores'
import {COMIC_CARD_ASPECT, getMediaAspectRatio} from '@/utils/gridLayout'
import {isNearPreviewContainerAspect} from '@/utils/gridSprite'
import {
  getCustomImageAspect,
  isAudioMediaType,
  isComicMediaType,
  isImageMediaType,
  isTextMediaType,
} from '@/utils/mediaType'
import {selectionPileRandom, selectionPileSeed} from '@/utils/selectionPile'

const WIDE_CARD_ASPECT = 16 / 9

/** Mosaic and squares have their own geometry, so the section ratio does not apply there. */
function sectionAspect(mediaType: MediaType | null | undefined, view: number): number | null {
  return Number(view) === 3 || Number(view) === 6 ? null : getCustomImageAspect(mediaType)
}

/** Card preview aspect (width / height) for an inspector card preview. */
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

  const custom = sectionAspect(mediaType, view)
  if (custom) return custom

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

export type InspectorStickerThumbFit = 'contain' | 'cover' | 'fill'

/** Same crop as the matching card preview: letterbox, fill, or stretch. */
export function inspectorStickerThumbFit({
  itemType,
  view,
  mediaType,
  media,
}: {
  itemType: string
  view: number
  mediaType?: MediaType | null
  media?: Pick<MediaItem, 'width' | 'height'> | null
}): InspectorStickerThumbFit {
  if (itemType === 'tag') return 'cover'
  const custom = sectionAspect(mediaType, view)
  // Stretching is only fine for the ratio of a cover.
  if (isComicMediaType(mediaType ?? undefined)) return custom ? 'contain' : 'fill'
  if (isAudioMediaType(mediaType ?? undefined)) return 'cover'
  if (isImageMediaType(mediaType ?? undefined)) {
    const currentView = Number(view)
    return currentView === 3 || currentView === 5 || currentView === 6 ? 'cover' : 'contain'
  }
  if (isTextMediaType(mediaType ?? undefined)) return 'contain'
  return isNearPreviewContainerAspect(getMediaAspectRatio(media ?? {}, WIDE_CARD_ASPECT), custom ?? WIDE_CARD_ASPECT)
    ? 'cover'
    : 'contain'
}

export interface InspectorStickerPileItem {
  id?: number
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

export interface InspectorStickerPileCard {
  id: number
  aspect: number
}

export interface InspectorStickerPileMemory {
  width: number
  height: number
  stickers: Array<InspectorStickerPileItem & {id: number}>
}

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
const MAX_PILE_HEIGHT = 360

function jitter(random: () => number, span: number): number {
  return (random() * 2 - 1) * span
}

function clamp(value: number, min: number, max: number): number {
  if (min > max) return (min + max) / 2
  return Math.min(max, Math.max(min, value))
}

interface DraftSticker {
  width: number
  height: number
  bounds: {width: number; height: number}
  depth: number
  rotate: number
  brightness: number
  cx: number
  cy: number
}

interface CenterRange {
  minX: number
  maxX: number
  minY: number
  maxY: number
}

function scaleDraft(card: DraftSticker, scale: number): void {
  if (scale === 1) return
  card.width *= scale
  card.height *= scale
  card.bounds = {
    width: card.bounds.width * scale,
    height: card.bounds.height * scale,
  }
}

/** Centres that keep the rotated sticker inside the pile. */
function stickerCenterRange(
  card: DraftSticker,
  innerW: number,
  innerH: number,
): CenterRange {
  return {
    minX: card.bounds.width / 2,
    maxX: innerW - card.bounds.width / 2,
    minY: card.bounds.height / 2,
    maxY: innerH - card.bounds.height / 2,
  }
}

function placeInRange(card: DraftSticker, range: CenterRange, random: () => number): void {
  card.cx = clamp(range.minX + random() * Math.max(0, range.maxX - range.minX), range.minX, range.maxX)
  card.cy = clamp(range.minY + random() * Math.max(0, range.maxY - range.minY), range.minY, range.maxY)
}

function placeTowardCorner(
  card: DraftSticker,
  innerW: number,
  innerH: number,
  cornerX: 0 | 1,
  cornerY: 0 | 1,
): void {
  const range = stickerCenterRange(card, innerW, innerH)
  card.cx = cornerX === 0 ? range.minX : range.maxX
  card.cy = cornerY === 0 ? range.minY : range.maxY
}

/** Lay out the pile: the first pair sits apart, later cards take random places. */
export function inspectorStickerPileLayout(
  columnWidth: number,
  aspects: number[],
  seed = 1,
): InspectorStickerPileLayout {
  const width = Number.isFinite(columnWidth) && columnWidth > 0 ? columnWidth : 0
  if (!aspects.length || !width) return {stickers: [], height: 132}

  const random = selectionPileRandom(seed || 1)
  const available = Math.max(0, width - 2 * SHADOW_MARGIN)
  const drafted: DraftSticker[] = aspects.map((aspect, index) => {
    const depth = aspects.length - index - 1
    const size = inspectorStickerSize(aspect, width * INSPECTOR_STICKER_WIDTH_SHARE)
    const rotate = depth === 0 ? 0 : jitter(random, 16)
    const bounds = inspectorStickerRotatedBounds(size.width, size.height, rotate)
    return {
      ...size,
      bounds,
      depth,
      rotate,
      brightness: depth === 0 ? 1 : Math.max(0.7, 1 - 0.1 * depth),
      cx: 0,
      cy: 0,
    }
  })

  const maxInnerH = Math.max(120, Math.min(MAX_PILE_HEIGHT - 2 * SHADOW_MARGIN, width - 2 * SHADOW_MARGIN))
  const innerW = available
  const fit = Math.min(
    1,
    ...drafted.map(card => Math.min(
      innerW / Math.max(card.bounds.width, 1),
      maxInnerH / Math.max(card.bounds.height, 1),
    )),
  )
  for (const card of drafted) scaleDraft(card, fit)

  const tallestBounds = Math.max(...drafted.map(card => card.bounds.height))
  const innerH = drafted.length > 1
    ? Math.max(tallestBounds, multiCardPileHeight(width, aspects) - 2 * SHADOW_MARGIN)
    : Math.min(maxInnerH, Math.max(120, tallestBounds))

  const front = drafted[drafted.length - 1]
  if (drafted.length === 1) {
    placeInRange(front, stickerCenterRange(front, innerW, innerH), random)
  } else {
    const behind = drafted[drafted.length - 2]
    const cornerX = random() < 0.5 ? 0 : 1
    const cornerY = random() < 0.5 ? 0 : 1
    // First card can sit off-centre; the second takes the opposite corner so more of it stays visible.
    placeTowardCorner(front, innerW, innerH, cornerX, cornerY)
    placeTowardCorner(behind, innerW, innerH, cornerX === 0 ? 1 : 0, cornerY === 0 ? 1 : 0)
    for (const card of drafted) {
      if (card === front || card === behind) continue
      placeInRange(card, stickerCenterRange(card, innerW, innerH), random)
    }
  }

  const height = Math.max(132, Math.ceil(innerH + 2 * SHADOW_MARGIN))
  const stickers = drafted.map(card => ({
    width: card.width,
    height: card.height,
    left: SHADOW_MARGIN + card.cx - card.width / 2,
    top: SHADOW_MARGIN + card.cy - card.height / 2,
    rotate: card.rotate,
    brightness: card.brightness,
  }))
  return {stickers, height}
}

function pileBrightness(depth: number): number {
  return depth === 0 ? 1 : Math.max(0.7, 1 - 0.1 * depth)
}

function stickerFitsBox(
  sticker: Pick<InspectorStickerPileItem, 'width' | 'height' | 'left' | 'top' | 'rotate'>,
  columnWidth: number,
  pileHeight: number,
): boolean {
  const bounds = inspectorStickerRotatedBounds(sticker.width, sticker.height, sticker.rotate)
  const x = sticker.left + sticker.width / 2
  const y = sticker.top + sticker.height / 2
  return x - bounds.width / 2 >= SHADOW_MARGIN - 0.01
    && x + bounds.width / 2 <= columnWidth - SHADOW_MARGIN + 0.01
    && y - bounds.height / 2 >= SHADOW_MARGIN - 0.01
    && y + bounds.height / 2 <= pileHeight - SHADOW_MARGIN + 0.01
}

function clampStickerCenter(
  sticker: InspectorStickerPileItem,
  columnWidth: number,
  pileHeight: number,
): InspectorStickerPileItem {
  const bounds = inspectorStickerRotatedBounds(sticker.width, sticker.height, sticker.rotate)
  const minX = SHADOW_MARGIN + bounds.width / 2
  const maxX = columnWidth - SHADOW_MARGIN - bounds.width / 2
  const minY = SHADOW_MARGIN + bounds.height / 2
  const maxY = pileHeight - SHADOW_MARGIN - bounds.height / 2
  const cx = clamp(sticker.left + sticker.width / 2, minX, maxX)
  const cy = clamp(sticker.top + sticker.height / 2, minY, maxY)
  return {
    ...sticker,
    left: cx - sticker.width / 2,
    top: cy - sticker.height / 2,
  }
}

function reuseSticker(
  previous: InspectorStickerPileItem,
  card: InspectorStickerPileCard,
  columnWidth: number,
  previousWidth: number,
  pileHeight: number,
): InspectorStickerPileItem {
  const size = inspectorStickerSize(card.aspect, columnWidth * INSPECTOR_STICKER_WIDTH_SHARE)
  const scale = previousWidth > 0 ? columnWidth / previousWidth : 1
  const cx = (previous.left + previous.width / 2) * scale
  const cy = (previous.top + previous.height / 2) * scale
  return clampStickerCenter({
    id: card.id,
    width: size.width,
    height: size.height,
    left: cx - size.width / 2,
    top: cy - size.height / 2,
    rotate: previous.rotate,
    brightness: previous.brightness,
  }, columnWidth, pileHeight)
}

/** Drop a new sticker onto the cards already in the pile, with its own stable random pose. */
function placeAddedSticker(
  card: InspectorStickerPileCard,
  columnWidth: number,
  pileHeight: number,
  underneath: InspectorStickerPileItem[],
  onTop: boolean,
): InspectorStickerPileItem {
  const random = selectionPileRandom(selectionPileSeed([card.id, underneath.length, Math.round(columnWidth)]))
  const size = inspectorStickerSize(card.aspect, columnWidth * INSPECTOR_STICKER_WIDTH_SHARE)
  const rotate = onTop ? 0 : jitter(random, 16)
  const bounds = inspectorStickerRotatedBounds(size.width, size.height, rotate)
  const minX = SHADOW_MARGIN + bounds.width / 2
  const maxX = columnWidth - SHADOW_MARGIN - bounds.width / 2
  const minY = SHADOW_MARGIN + bounds.height / 2
  const maxY = pileHeight - SHADOW_MARGIN - bounds.height / 2
  const cx = clamp(minX + random() * Math.max(0, maxX - minX), minX, maxX)
  const cy = clamp(minY + random() * Math.max(0, maxY - minY), minY, maxY)

  return clampStickerCenter({
    id: card.id,
    width: size.width,
    height: size.height,
    left: cx - size.width / 2,
    top: cy - size.height / 2,
    rotate,
    brightness: 1,
  }, columnWidth, pileHeight)
}

/** Put the second card opposite the first so more of it stays visible. */
function placeSecondSticker(
  card: InspectorStickerPileCard,
  columnWidth: number,
  pileHeight: number,
  first: InspectorStickerPileItem,
): InspectorStickerPileItem {
  const size = inspectorStickerSize(card.aspect, columnWidth * INSPECTOR_STICKER_WIDTH_SHARE)
  const bounds = inspectorStickerRotatedBounds(size.width, size.height, 0)
  const minX = SHADOW_MARGIN + bounds.width / 2
  const maxX = columnWidth - SHADOW_MARGIN - bounds.width / 2
  const minY = SHADOW_MARGIN + bounds.height / 2
  const maxY = pileHeight - SHADOW_MARGIN - bounds.height / 2
  const firstCx = first.left + first.width / 2
  const firstCy = first.top + first.height / 2
  const cx = firstCx <= columnWidth / 2 ? maxX : minX
  const cy = firstCy <= pileHeight / 2 ? maxY : minY

  return clampStickerCenter({
    id: card.id,
    width: size.width,
    height: size.height,
    left: cx - size.width / 2,
    top: cy - size.height / 2,
    rotate: 0,
    brightness: 1,
  }, columnWidth, pileHeight)
}

function multiCardPileHeight(columnWidth: number, aspects: number[]): number {
  // Reserve space for rotation and separation even when every preview is wide.
  const tallest = Math.max(...aspects.map(aspect =>
    inspectorStickerSize(aspect, columnWidth, Infinity).height,
  ))
  const target = tallest + columnWidth * 0.2
  return Math.ceil(Math.max(120 + 2 * SHADOW_MARGIN, Math.min(MAX_PILE_HEIGHT, columnWidth, target)))
}

function freshPileMemory(
  columnWidth: number,
  cards: InspectorStickerPileCard[],
): InspectorStickerPileMemory {
  const layout = inspectorStickerPileLayout(
    columnWidth,
    cards.map(card => card.aspect),
    selectionPileSeed(cards.map(card => card.id)),
  )
  return {
    width: columnWidth,
    height: layout.height,
    stickers: layout.stickers.map((sticker, index) => ({...sticker, id: cards[index].id})),
  }
}

/**
 * Keep poses of stickers that are already in the pile.
 * The second card lands opposite the first; later cards take a random place.
 */
export function inspectorStickerPileAdvance(
  columnWidth: number,
  cards: InspectorStickerPileCard[],
  previous?: InspectorStickerPileMemory | null,
): InspectorStickerPileMemory {
  const width = Number.isFinite(columnWidth) && columnWidth > 0 ? columnWidth : 0
  if (!cards.length || !width) return {width, height: 132, stickers: []}

  const previousById = new Map((previous?.stickers ?? []).map(sticker => [sticker.id, sticker]))
  const kept = cards.filter(card => previousById.has(card.id))
  if (!previous || !previous.width || !kept.length) return freshPileMemory(width, cards)

  let height = cards.length > 1
    ? multiCardPileHeight(width, cards.map(card => card.aspect))
    : 132
  for (const card of kept) {
    const pose = previousById.get(card.id)
    if (!pose) continue
    const size = inspectorStickerSize(card.aspect, width * INSPECTOR_STICKER_WIDTH_SHARE)
    const bounds = inspectorStickerRotatedBounds(size.width, size.height, pose.rotate)
    height = Math.max(height, Math.ceil(bounds.height + 2 * SHADOW_MARGIN))
  }
  for (const card of cards) {
    if (previousById.has(card.id)) continue
    const size = inspectorStickerSize(card.aspect, width * INSPECTOR_STICKER_WIDTH_SHARE)
    const bounds = inspectorStickerRotatedBounds(size.width, size.height, 16)
    height = Math.max(height, Math.ceil(bounds.height + 2 * SHADOW_MARGIN))
  }

  const stickers: Array<InspectorStickerPileItem & {id: number}> = []
  for (const [index, card] of cards.entries()) {
    const previousPose = previousById.get(card.id)
    const depth = cards.length - index - 1
    const sticker = previousPose
      ? reuseSticker(previousPose, card, width, previous.width, height)
      : cards.length === 2 && stickers.length === 1
        ? placeSecondSticker(card, width, height, stickers[0])
        : placeAddedSticker(card, width, height, stickers, depth === 0)
    stickers.push({
      ...sticker,
      id: card.id,
      brightness: pileBrightness(depth),
    })
  }

  for (const sticker of stickers) {
    const bounds = inspectorStickerRotatedBounds(sticker.width, sticker.height, sticker.rotate)
    height = Math.max(height, Math.ceil(sticker.top + sticker.height / 2 + bounds.height / 2 + SHADOW_MARGIN))
  }
  const fitted = stickers.map(sticker => {
    const next = stickerFitsBox(sticker, width, height)
      ? sticker
      : clampStickerCenter(sticker, width, height)
    return {...next, id: sticker.id}
  })
  return {width, height: Math.max(132, height), stickers: fitted}
}
