import {setNotification} from '@/services/notificationService'
import {openSceneScraperSettings} from './sceneScraperNoConfigNotify'
import type {StudioAutoScrapeResult} from './studioAutoScrape'

type TranslateFn = (key: string, params?: Record<string, string | number>) => string

const KNOWN_ERRORS = new Set([
  'not_found',
  'no_api_key',
  'api_error',
  'rate_limited',
  'unknown_error',
])

export function studioScrapeErrorMessage(
  error: string | undefined,
  t: TranslateFn,
): string {
  const key = error && KNOWN_ERRORS.has(error) ? error : 'unknown_error'
  return t(`scraper.studio_auto_scrape_error.${key}`)
}

export function buildStudioScrapeFailureText({
  tagName,
  error,
  errorDetail,
  t,
}: {
  tagName?: string | null
  error?: string
  errorDetail?: string | null
  t: TranslateFn
}): string {
  const name = String(tagName || '').trim()
  const reason = studioScrapeErrorMessage(error, t)
  const detail = String(errorDetail || '').trim()
  const lines = [
    ...(name ? [name] : []),
    reason,
  ]
  if (detail && detail !== reason) lines.push(detail)
  return lines.join('\n')
}

/** Failure toast with the concrete reason (and server detail when the code alone is too vague). */
export function notifyStudioAutoScrapeFailure({
  result,
  t,
  title,
  text,
  type,
}: {
  result: Pick<StudioAutoScrapeResult, 'tagName' | 'error' | 'errorDetail' | 'siteName'>
  t: TranslateFn
  title?: string
  text?: string
  type?: 'warning' | 'error'
}): number {
  const error = result.error || 'unknown_error'
  const isNotFound = error === 'not_found'
  const needsApiKey = error === 'no_api_key'

  return setNotification({
    type: type || (isNotFound ? 'warning' : 'error'),
    title: title || t('scraper.auto_scrape_failed'),
    text: text || buildStudioScrapeFailureText({
      tagName: result.siteName || result.tagName,
      error,
      errorDetail: result.errorDetail,
      t,
    }),
    timeout: needsApiKey ? 12000 : undefined,
    actions: needsApiKey
      ? [
        {
          id: 'studio-scraper-open-settings',
          text: t('scraper.open_settings'),
          icon: 'cog-outline',
          action: () => openSceneScraperSettings(),
          hide: true,
        },
      ]
      : [],
  })
}
