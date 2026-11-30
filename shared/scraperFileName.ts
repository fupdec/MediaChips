import {parseMediaFilePath} from './mediaPath'

export const DEFAULT_SCRAPER_FILE_NAME_TEMPLATE = '{title} ({year})'

export interface ScraperFileNameData {
  title?: string | null
  /** Any date string starting with a 4-digit year (ISO date, "2019", …). */
  releaseDate?: string | null
  studio?: string | null
  id?: string | number | null
}

const MAX_BASENAME_LENGTH = 200
const WINDOWS_RESERVED = /^(con|prn|aux|nul|com[1-9]|lpt[1-9])$/i

/** Make one path segment safe on Windows, macOS, Linux and SMB/NAS shares. */
export function sanitizeFileNameSegment(value: string): string {
  let out = value
    .replace(/[\x00-\x1f<>:"/\\|?*]/g, ' ')
    .replace(/\s+/g, ' ')
    .trim()
  // Windows forbids trailing dots/spaces.
  out = out.replace(/[. ]+$/g, '').replace(/^\.+/, '')
  if (WINDOWS_RESERVED.test(out)) out = `${out}_`
  if (out.length > MAX_BASENAME_LENGTH) out = out.slice(0, MAX_BASENAME_LENGTH).trimEnd()
  return out
}

/**
 * Build a new basename (with the original extension) from a template.
 * Placeholders: {title} {year} {studio} {id}. Empty placeholders are dropped
 * together with their surrounding brackets so "{title} ({year})" degrades to "Title".
 * Returns null when nothing usable can be built or the name would not change.
 */
export function buildScraperFileName(
  template: string,
  data: ScraperFileNameData,
  currentBasename: string,
): string | null {
  const year = /^\d{4}/.test(String(data.releaseDate ?? '').trim())
    ? String(data.releaseDate).trim().slice(0, 4)
    : ''
  const values: Record<string, string> = {
    title: String(data.title ?? '').trim(),
    year,
    studio: String(data.studio ?? '').trim(),
    id: data.id == null ? '' : String(data.id).trim(),
  }
  const source = template.trim() || DEFAULT_SCRAPER_FILE_NAME_TEMPLATE
  // Without a title there is nothing meaningful to rename to.
  if (/\{title\}/.test(source) && !values.title) return null

  let result = source
    .replace(/\s*[([{<]\s*\{(\w+)\}\s*[)\]}>]/g, (match, key: string) => (
      key in values && !values[key] ? '' : match
    ))
    .replace(/\{(\w+)\}/g, (_m, key: string) => values[key] ?? '')
  result = sanitizeFileNameSegment(result)
  if (!result) return null

  const {ext, basename} = parseMediaFilePath(currentBasename)
  const next = `${result}${ext}`
  return next === basename ? null : next
}

/** Join a new basename onto the directory of the current full path, keeping its separator style. */
export function replaceBasename(fullPath: string, newBasename: string): string {
  const index = Math.max(fullPath.lastIndexOf('/'), fullPath.lastIndexOf('\\'))
  return index >= 0 ? `${fullPath.slice(0, index + 1)}${newBasename}` : newBasename
}
