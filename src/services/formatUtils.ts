import {sanitizeInlineHtml} from '@/utils/sanitizeHtml'
import type { FilterCondition, FilterObject, ReadableFileSize } from '@/types/common'
import {checkColorForDarkText, hexToRgba as hexToRgbaFromHeader, isNearWhiteColor} from '@/utils/headerColorUtils'
import {tokenMatchesQueryPart} from '@shared/globalSearchMatch'
import {tagChipNeedsContrastText, tagChipNeedsOutlinedInk} from '@shared/tagChipColor'
import {getEffectiveVideoHeight} from '@shared/itemsGroupBy'

export {textMatchesGlobalSearchQuery} from '@shared/globalSearchMatch'

interface HoverPreviewOptions {
  maxSize?: number
  defaultRatio?: number
}

export function getHoverPreviewDimensions(
  width: number,
  height: number,
  { maxSize = 180, defaultRatio = 16 / 9 }: HoverPreviewOptions = {},
): { previewWidth: number; previewHeight: number } {
  const w = Number(width) || 0
  const h = Number(height) || 0
  let ratio = defaultRatio

  if (w > 0 && h > 0) {
    ratio = w / h
  }

  ratio = Math.min(Math.max(ratio, 9 / 16), 21 / 9)

  if (ratio >= 1) {
    return {
      previewWidth: maxSize,
      previewHeight: Math.round(maxSize / ratio),
    }
  }

  return {
    previewWidth: Math.round(maxSize * ratio),
    previewHeight: maxSize,
  }
}

export function getTagHoverPreviewDimensions(
  thumbType: string,
  imageAspectRatio?: number | null,
  maxSize = 180,
): { previewWidth: number; previewHeight: number } {
  const ratio = thumbType === 'avatar'
    ? 1
    : (imageAspectRatio && imageAspectRatio > 0 ? imageAspectRatio : 1)

  return getHoverPreviewDimensions(0, 0, { maxSize, defaultRatio: ratio })
}

export function getRandomId(): string {
  return Math.random().toString(16).slice(2)
}

export function getFilterObject(obj: Partial<FilterObject> = {}): FilterObject {
  const result: FilterObject = {
    id: null,
    param: null,
    type: null,
    cond: null,
    val: null,
    note: null,
    active: true,
    lock: false,
    order: null,
    clientKey: Math.random().toString(16).slice(2),
    ...obj,
  }
  return result
}

export function getReadableFileSize(bytes: number, isObject?: false): string
export function getReadableFileSize(bytes: number, isObject: true): ReadableFileSize
export function getReadableFileSize(bytes: number, isObject = false): string | ReadableFileSize {
  const result: ReadableFileSize = { number: bytes, text: 'B' }

  // Binary units throughout (1 KB = 1024 B), as file managers on Windows show them. The old
  // mix of decimal thresholds and binary division printed 1,000,001 bytes as "0.94 MB".
  const units = ['KB', 'MB', 'GB', 'TB']
  let value = bytes
  let unit = -1
  // Plain bytes stay exact below 1 KB; above it, step up when the next unit would round to 1.00.
  while (unit < units.length - 1 && (unit < 0 ? value >= 1024 : Number((value / 1024).toFixed(2)) >= 1)) {
    value /= 1024
    unit += 1
  }
  if (unit >= 0) {
    result.number = value.toFixed(2)
    result.text = units[unit]
  }

  return isObject ? result : `${result.number} ${result.text}`
}

export function getReadableDuration(duration: number): string {
  const sec = Math.floor(duration)
  const h = (sec / 3600) ^ 0
  const m = ((sec - h * 3600) / 60) ^ 0
  const s = sec - h * 3600 - m * 60

  const hStr = h > 0 ? (h < 10 ? '0' + h + ':' : h + ':') : ''
  const mStr = m < 10 ? '0' + m : String(m)
  const sStr = s < 10 ? '0' + s : String(s)

  return hStr + mStr + ':' + sStr
}

/** Bitrates are decimal (1 Mbps = 1,000,000 bps, as ffprobe and players report them). */
export function getReadableBitrate(value: number): string {
  if (value >= 1_000_000) {
    const mbps = value / 1_000_000
    return (mbps < 10 ? Number(mbps.toFixed(1)) : Math.round(mbps)) + ' Mbps'
  }
  if (value >= 1000) return Math.round(value / 1000) + ' Kbps'
  return Math.round(value) + ' bps'
}

/** Color / tier key (sd|hd|fhd|uhd) from effective height — landscape and portrait. */
export function getVideoQualityTone(width: number, height: number): 'sd' | 'hd' | 'fhd' | 'uhd' {
  const effective = getEffectiveVideoHeight(width, height) ?? (Math.min(width, height) || height)
  if (effective < 720) return 'sd'
  if (effective < 1080) return 'hd'
  if (effective < 1800) return 'fhd'
  return 'uhd'
}

/** Badge label: landscape SD/HD/FHD/UHD, portrait always Vert (tone still follows height). */
export function getReadableVideoQuality(width: number, height: number): string {
  if (width <= height) return 'Vert'
  return getVideoQualityTone(width, height).toUpperCase()
}

/** Short label like "1080p" / "4K", using the same tiers as resolution grouping. */
export function getReadableVideoHeight(width: number, height: number): string {
  const effective = getEffectiveVideoHeight(width, height)
  if (effective == null) return height + 'p'
  if (effective >= 1800) return '4K'
  if (effective >= 1440) return '1440p'
  if (effective >= 1080) return '1080p'
  if (effective >= 720) return '720p'
  return Math.min(width, height) + 'p'
}

export function getFileNameFromPath(fullPath: string): string {
  return fullPath.split('\\').pop()!.split('/').pop()!.replace(/\.[^/.]+$/, '')
}

export function getFileExtensionFromPath(fullPath: string): string {
  return fullPath.split('.').pop()!.toLowerCase()
}

export function getDateFromMs(ms: number, locale?: string | null): string {
  const date = new Date(ms)
  const intl = appIntlLocale(locale)
  return date.toLocaleDateString(intl) + ' ' + date.toLocaleTimeString(intl)
}

const APP_INTL_LOCALES: Record<string, string> = {
  en: 'en',
  de: 'de',
  es: 'es',
  fr: 'fr',
  ja: 'ja',
  pt: 'pt-BR',
  ru: 'ru',
  cn: 'zh-CN',
  tw: 'zh-TW',
  it: 'it',
  ko: 'ko',
  pl: 'pl',
  tr: 'tr',
}

/** BCP-47 tag for an app locale code ("cn" -> "zh-CN"), so dates follow the app language, not the OS. */
export function appIntlLocale(locale?: string | null): string | undefined {
  return APP_INTL_LOCALES[String(locale || '')] || undefined
}

/** Display-only formatting for filter date values stored as YYYY-MM-DD. */
export function formatFilterDateDisplay(value: unknown, locale?: string | null): string {
  if (value == null || value === '') return ''
  const raw = String(value).trim()
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(raw)
  if (!match) return raw

  const year = Number(match[1])
  const month = Number(match[2])
  const day = Number(match[3])
  const date = new Date(year, month - 1, day)
  if (
    Number.isNaN(date.getTime())
    || date.getFullYear() !== year
    || date.getMonth() !== month - 1
    || date.getDate() !== day
  ) {
    return raw
  }

  const resolvedLocale = appIntlLocale(locale)
  return date.toLocaleDateString(resolvedLocale, {
    year: 'numeric',
    month: 'long',
    day: 'numeric',
  })
}

export function getDateForDB(ms?: number | null): string {
  const date = ms ? new Date(ms) : new Date()
  return date.toISOString().replace('T', ' ').replace('Z', ' +00:00')
}

export {foundByChars} from '@shared/tagAutocompleteMatch'

export function highlightChars(string: string, query: string, is_default?: boolean): string {
  return sanitizeInlineHtml(highlightCharsRaw(string, query, is_default))
}

function highlightCharsRaw(string: string, query: string, is_default?: boolean): string {
  const highlight = (str: string, q: string): string => {
    if (!q) return str
    const lower = str.toLowerCase()
    const index = lower.indexOf(q.toLowerCase())
    if (index >= 0) {
      return (
        str.substring(0, index) +
        '<b>' +
        str.substring(index, index + q.length) +
        '</b>' +
        str.substring(index + q.length)
      )
    }
    return str
  }

  if (is_default) return highlight(string, query)

  let res = string
  if (!query || !string) return string

  for (let i = 0; i < query.length; i++) {
    const char = query[i]
    const lastBold = res.lastIndexOf('</b>')
    if (lastBold >= 0) {
      res = res.slice(0, lastBold + 4) + highlight(res.slice(lastBold + 4), char)
    } else {
      res = highlight(res, char)
    }
  }

  return res
}

const GLOBAL_SEARCH_WORD_MATCH = /[\p{L}\p{N}]+/gu

function wrapGlobalSearchHighlight(text: string): string {
  return `<mark class="global-search__hl">${text}</mark>`
}

/**
 * Highlight text the same way global search matches it:
 * prefer a contiguous query match, otherwise highlight matching word prefixes.
 */
export function highlightGlobalSearchText(text: string, rawQuery: string): string {
  return sanitizeInlineHtml(highlightGlobalSearchTextRaw(text, rawQuery))
}

function highlightGlobalSearchTextRaw(text: string, rawQuery: string): string {
  const source = String(text || '')
  const query = String(rawQuery || '').trim()
  if (!source || !query) return source

  const lowerSource = source.toLowerCase()
  const lowerQuery = query.toLowerCase()
  const fullIndex = lowerSource.indexOf(lowerQuery)
  if (fullIndex >= 0) {
    return (
      source.slice(0, fullIndex)
      + wrapGlobalSearchHighlight(source.slice(fullIndex, fullIndex + query.length))
      + source.slice(fullIndex + query.length)
    )
  }

  const parts = lowerQuery.split(/\s+/).filter(Boolean)
  if (!parts.length) return source

  let result = ''
  let lastIndex = 0
  GLOBAL_SEARCH_WORD_MATCH.lastIndex = 0

  for (const match of source.matchAll(GLOBAL_SEARCH_WORD_MATCH)) {
    const token = match[0]
    const index = match.index ?? 0
    result += source.slice(lastIndex, index)

    const tokenLower = token.toLowerCase()
    const matchedPart = parts.find((part) => tokenMatchesQueryPart(tokenLower, part))
    if (matchedPart) {
      const hlLen = Math.min(matchedPart.length, token.length)
      result += wrapGlobalSearchHighlight(token.slice(0, hlLen)) + token.slice(hlLen)
    } else {
      result += token
    }

    lastIndex = index + token.length
  }

  result += source.slice(lastIndex)
  return result
}

export function getTextColor(color: string | null | undefined, is_outlined?: boolean): string {
  if (!color) return ''
  // Near-white outlines disappear on light surfaces — fall back to dark ink.
  if (is_outlined) {
    return isNearWhiteColor(color) ? '#424242' : color
  }

  return checkColorForDarkText(color) ? 'white' : 'black'
}

/**
 * Inline text color for colored tag chips. Only force contrast on flat/elevated
 * (filled backgrounds). Other variants use Vuetify's color as ink/underlay —
 * overriding it strips the custom hue (grey pills, white text).
 */
export function getTagChipTextColor(
  color: string | null | undefined,
  variant: string | null | undefined,
): string | undefined {
  if (!color) return undefined
  if (tagChipNeedsContrastText(variant)) {
    return getTextColor(color, false) || undefined
  }
  if (tagChipNeedsOutlinedInk(variant)) {
    const ink = getTextColor(color, true)
    // Same as chip color → redundant; only keep near-white → dark ink override.
    return ink && ink !== color ? ink : undefined
  }
  return undefined
}

export function getTagChipTextStyle(
  color: string | null | undefined,
  variant: string | null | undefined,
): {color: string} | undefined {
  const textColor = getTagChipTextColor(color, variant)
  return textColor ? {color: textColor} : undefined
}

export function getListCond(type: string | null | undefined): FilterCondition[] {
  if (type === 'number' || type === 'date' || type === 'rating') {
    return [
      { cond: '=', icon: 'equal', text: 'equal' },
      { cond: '!==', icon: 'not-equal-variant', text: 'not equal' },
      { cond: '>', icon: 'greater-than', text: 'greater than' },
      { cond: '<', icon: 'less-than', text: 'less than' },
      { cond: '>=', icon: 'greater-than-or-equal', text: 'greater than or equal' },
      { cond: '<=', icon: 'less-than-or-equal', text: 'less than or equal' },
    ]
  }

  if (type === 'string') {
    return [
      { cond: 'like', icon: 'equal', text: 'includes' },
      { cond: 'not like', icon: 'not-equal-variant', text: 'excludes' },
      { cond: 'under folder', icon: 'folder-outline', text: 'under folder' },
      { cond: 'starts with', icon: 'contain-start', text: 'starts with' },
      { cond: 'is null', icon: 'code-brackets', text: 'empty' },
      { cond: 'not null', icon: 'dots-horizontal', text: 'not empty' },
      { cond: 'regex', icon: 'regex', text: 'regex' },
    ]
  }

  if (type === 'array') {
    // Labels mirror includes: "excludes one of" = has none; "excludes all" = missing at least one.
    return [
      { cond: 'in', icon: 'math-norm', text: 'includes one of' },
      { cond: 'in all', icon: 'equal', text: 'includes all' },
      { cond: 'in only', icon: 'target', text: 'only' },
      { cond: 'not in', icon: 'not-equal-variant', text: 'excludes one of' },
      { cond: 'not in all', icon: 'not-equal', text: 'excludes all' },
      { cond: 'is null', icon: 'code-brackets', text: 'empty' },
      { cond: 'not null', icon: 'dots-horizontal', text: 'not empty' },
    ]
  }

  if (type === 'boolean') {
    return [
      { cond: '=', icon: 'check', text: 'yes' },
      { cond: '!=', icon: 'close', text: 'no' },
    ]
  }

  return []
}

export function validateName(str: string): true | string {
  const trimmed = str.trim().toLowerCase()
  if (trimmed.length === 0) return 'validation.name_required'
  if (trimmed.length > 50) return 'validation.name_too_long'
  if (/[\\\/\%"?<>{}\[\]]/g.test(trimmed)) {
    return 'validation.name_invalid_chars'
  }
  return true
}

export function transformTextToArray(str: string): string[] {
  return [...new Set(str.trim().split(/\r?\n/).map(s => s.trim()).filter(Boolean))]
}

export function hexToRgba(hex: string, opacity?: number): string {
  return hexToRgbaFromHeader(hex, opacity)
}

export function cloneObject<T>(obj: T): T {
  return JSON.parse(JSON.stringify(obj))
}
