import {comicReadPercent, comicSeriesLabel} from '@shared/comics'
import dayjs from 'dayjs'
import {
  getReadableBitrate,
  getReadableDuration,
  getReadableFileSize,
} from '@/services/formatUtils'
import {getMediaTypeName} from '@/utils/mediaTypeI18n'
import type {MediaItem} from '@/types/stores'

/**
 * "File information" rows shown for a media item (inspector panel, context-menu detail card).
 * Built only from the item already in memory — no requests.
 */

export type ItemFact = {
  key: string
  label: string
  value: string
}

type Translate = (key: string) => string
type MediaTypeLike = Parameters<typeof getMediaTypeName>[0]

export interface MediaFactsOptions {
  t: Translate
  mediaType?: MediaTypeLike | null
  /** Width/height detected from the thumbnail when the item has none. */
  fallbackWidth?: number
  fallbackHeight?: number
  includeViews?: boolean
}

export function formatFactDate(value: unknown): string {
  if (value == null || value === '') return ''
  const parsed = dayjs(String(value))
  return parsed.isValid() ? parsed.format('YYYY-MM-DD HH:mm') : String(value)
}

function pushFact(facts: ItemFact[], key: string, label: string, value: unknown): void {
  if (value == null || value === '') return
  const text = String(value)
  if (!text.trim()) return
  facts.push({key, label, value: text})
}

const positive = (value: unknown): number => {
  const num = Number(value)
  return Number.isFinite(num) && num > 0 ? num : 0
}

export function buildMediaFacts(media: MediaItem, options: MediaFactsOptions): ItemFact[] {
  const {t} = options
  const facts: ItemFact[] = []

  const width = positive(media.width) || positive(options.fallbackWidth)
  const height = positive(media.height) || positive(options.fallbackHeight)
  if (width > 0 && height > 0) {
    pushFact(facts, 'resolution', t('settings_labels.appearance.resolution'), `${width}×${height}`)
  }

  const pages = positive(media.pageCount)
  if (pages) {
    pushFact(facts, 'series', t('comics.series'), comicSeriesLabel({
      series: media.series, volume: media.seriesVolume, number: media.seriesNumber,
    }))
    pushFact(facts, 'pageCount', t('comics.page_count'), String(pages))
    const read = comicReadPercent({...media, finished: media.comicFinished})
    if (read) pushFact(facts, 'readProgress', t('comics.progress'), `${read}%`)
  }

  const duration = positive(media.duration)
  if (duration) pushFact(facts, 'duration', t('settings_labels.appearance.duration'), getReadableDuration(duration))

  const filesize = positive(media.filesize)
  if (filesize) pushFact(facts, 'filesize', t('settings_labels.appearance.filesize'), getReadableFileSize(filesize))

  pushFact(facts, 'ext', t('settings_labels.appearance.extension'), media.ext)

  if (options.mediaType) {
    pushFact(facts, 'mediaType', t('meta.settings.assignment_anchor_media'), getMediaTypeName(options.mediaType, t))
  }

  pushFact(facts, 'codec', t('settings_labels.appearance.codec'), media.codec)

  const bitrate = positive(media.bitrate)
  if (bitrate) pushFact(facts, 'bitrate', t('settings_labels.appearance.bitrate'), getReadableBitrate(bitrate))

  const fps = positive(media.fps)
  if (fps) pushFact(facts, 'fps', t('settings_labels.appearance.framerate'), `${fps}`)

  if (options.includeViews) {
    const views = positive(media.views)
    if (views) pushFact(facts, 'views', t('settings_labels.appearance.number_of_views'), String(views))
  }

  pushFact(facts, 'mediaCreatedAt', t('editing.media_created'), formatFactDate(media.mediaCreatedAt))
  pushFact(facts, 'createdAt', t('editing.added'), formatFactDate(media.createdAt))
  pushFact(facts, 'updatedAt', t('editing.last_edit'), formatFactDate(media.updatedAt))
  pushFact(facts, 'viewedAt', t('editing.last_view'), formatFactDate(media.viewedAt))

  return facts
}

export function buildTagAssignmentFacts(
  counts: {media: number, tags: number} | null,
  t: Translate,
): ItemFact[] {
  if (!counts) return []
  return [
    {key: 'mediaAssignments', label: t('browser_layout.tag_assignments_media'), value: String(counts.media)},
    {key: 'tagAssignments', label: t('browser_layout.tag_assignments_tags'), value: String(counts.tags)},
  ]
}
