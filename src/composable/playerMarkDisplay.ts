import type { MarkDisplayVariant, PlayerMark } from '@/types/player'
import {
  CHAPTER_MARK_ICON,
  DEFAULT_BOOKMARK_ICON,
  FAVORITE_MARK_ICON,
  MARK_FILTER_CHAPTER,
  isChapterMark,
  normalizeMarkIcon,
} from '@shared/markIcons'

export function getMarkIcon(mark: PlayerMark, { variant = 'list' }: { variant?: MarkDisplayVariant } = {}) {
  if (mark.type === 'favorite') return FAVORITE_MARK_ICON
  if (mark.type === 'meta') {
    if (variant === 'timeline') return 'tooltip'
    return mark.meta?.icon || mark['tag.icon'] || 'tag'
  }
  if (mark.type === 'bookmark' || mark.type === 'scene') {
    if (mark.type === 'scene') return CHAPTER_MARK_ICON
    return normalizeMarkIcon(mark.icon, DEFAULT_BOOKMARK_ICON)
  }
  if (variant === 'timeline') return 'tooltip'
  return 'marker'
}

export function getMarkColor(mark: PlayerMark, { variant = 'list' }: { variant?: MarkDisplayVariant } = {}) {
  if (mark.type === 'favorite') return '#e91e63'
  if (isChapterMark(mark) || mark.type === 'scene') return '#26a69a'
  if (mark.type === 'bookmark') return '#f44336'
  if (mark.type === 'meta') return mark['tag.color'] || mark.tag?.color || '#2196f3'
  return variant === 'timeline' ? '#ffffff' : 'primary'
}

export const getMarkListIcon = (mark: PlayerMark) => getMarkIcon(mark, { variant: 'list' })
export const getMarkListColor = (mark: PlayerMark) => getMarkColor(mark, { variant: 'list' })
export const getMarkTimelineIcon = (mark: PlayerMark) => getMarkIcon(mark, { variant: 'timeline' })
export const getMarkTimelineColor = (mark: PlayerMark) => getMarkColor(mark, { variant: 'timeline' })

export function getMarkTypeFilterValue(mark: PlayerMark) {
  if (mark.type === 'meta') return mark.meta?.id || mark.metaId
  if (isChapterMark(mark) || mark.type === 'scene') return MARK_FILTER_CHAPTER
  return mark.type
}

export function filterMarksByTypes(marks: PlayerMark[], selectedTypes: Array<string | number>) {
  return marks.filter((mark) => {
    const type = getMarkTypeFilterValue(mark)
    return selectedTypes.some((selected) => selected == type)
  })
}

export function formatMarkTimeRange(
  mark: PlayerMark,
  formatDuration: (time: number) => string,
  { startOnly = false }: { startOnly?: boolean } = {},
) {
  let time = formatDuration(mark.time)
  if (mark.end && !startOnly) {
    time += ` – ${formatDuration(mark.end)}`
  }
  return time
}

export function getMarkTimelinePositionStyle(mark: PlayerMark, duration: number) {
  if (!duration || duration <= 0) return ''
  const percent = Math.max(0, Math.min(100, (Number(mark.time) || 0) / duration * 100))
  return `left: ${percent}%;`
}

export function getMarkTimelineWidthStyle(mark: PlayerMark, duration: number, controlsWidth: number) {
  if (!duration || duration <= 0 || !controlsWidth) return ''

  const start = Math.max(0, Math.min(duration, Number(mark.time) || 0))
  const end = Math.max(start, Math.min(duration, Number(mark.end) || start))
  const widthPercentage = (end - start) / duration * 100
  return `width: ${controlsWidth / 100 * widthPercentage}px;`
}
