import {useOperationsStore} from '@/stores/operations'
import {useSettingsStore} from '@/stores/settings'
import {
  buildScraperFileName,
  DEFAULT_SCRAPER_FILE_NAME_TEMPLATE,
  replaceBasename,
  type ScraperFileNameData,
} from '@shared/scraperFileName'
import {parseMediaFilePath} from '@shared/mediaPath'

export function getScraperRenameTemplate(): string {
  const value = String(useSettingsStore().scraperRenameTemplate || '').trim()
  return value || DEFAULT_SCRAPER_FILE_NAME_TEMPLATE
}

export function isScraperRenameDefaultOn(): boolean {
  return String(useSettingsStore().scraperRenameByDefault) === '1'
}

/** New full path for a media file after a scraper result, or null when nothing should change. */
export function planScraperRename(mediaPath: string | null | undefined, data: ScraperFileNameData): string | null {
  const current = String(mediaPath || '')
  if (!current) return null
  const next = buildScraperFileName(getScraperRenameTemplate(), data, parseMediaFilePath(current).basename)
  return next ? replaceBasename(current, next) : null
}

export interface ScraperRenameResult {
  renamed: boolean
  newPath?: string
  error?: string
}

/**
 * Rename the original through the durable originals queue (conflict: 'fail', so an
 * existing file is never replaced). Callers apply metadata first and treat a rename
 * failure as non-fatal.
 */
export async function renameMediaFromScraper(
  media: {id: number | string; path?: string | null},
  data: ScraperFileNameData,
): Promise<ScraperRenameResult> {
  const oldPath = String(media.path || '')
  const newPath = planScraperRename(oldPath, data)
  if (!newPath) return {renamed: false}
  try {
    const result = await useOperationsStore().renameFilePath({
      mediaId: Number(media.id),
      oldPath,
      newPath,
      notifyOnError: true,
    })
    if (!result?.success) return {renamed: false, error: 'Rename failed (the target name may already exist).'}
    return {renamed: true, newPath}
  } catch (err) {
    return {renamed: false, error: err instanceof Error ? err.message : String(err)}
  }
}
