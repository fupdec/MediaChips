import {reloadMetaCatalog} from '@/composable/metaCatalog'
import {setNotification} from '@/services/notificationService'
import {getApiErrorMessage} from '@/types/vue'
import {useSettingsStore} from '@/stores/settings'
import {ensurePerformerScraperMeta} from './ensurePerformerScraperMeta'
import {openSceneScraperSettings} from './sceneScraperNoConfigNotify'
import type {AutoScrapeTagResult} from '../stores/scraper'
import type {Meta} from '@/types/stores'

type TranslateFn = (key: string, params?: Record<string, string | number>) => string

const KNOWN_ERRORS = new Set([
  'not_found',
  'no_scraper_fields',
  'no_api_key',
  'api_error',
  'rate_limited',
  'unknown_error',
])

export function performerScrapeErrorMessage(
  error: string | undefined,
  t: TranslateFn,
): string {
  const key = error && KNOWN_ERRORS.has(error) ? error : 'unknown_error'
  return t(`scraper.auto_scrape_error.${key}`)
}

export function buildPerformerScrapeFailureText({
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
  const reason = performerScrapeErrorMessage(error, t)
  const name = String(tagName || '').trim()
  const detail = String(errorDetail || '').trim()
  const lines = [
    ...(name ? [name] : []),
    reason,
  ]
  if (detail && detail !== reason) lines.push(detail)
  return lines.join('\n')
}

async function runQuickPerformerScraperSetup(
  meta: Meta,
  t: TranslateFn,
): Promise<void> {
  try {
    const result = await ensurePerformerScraperMeta({
      parentMeta: meta,
      t: (key, fallback) => {
        const translated = t(key)
        return translated === key && fallback ? fallback : translated
      },
    })
    void reloadMetaCatalog()

    const needsApiKey = !String(useSettingsStore().tpdbApiKey || '').trim()
    setNotification({
      type: 'success',
      title: t('settings_labels.tools.create_performer_meta_done'),
      text: t('settings_labels.tools.create_performer_meta_summary', {
        created: result.createdFields,
        mapped: result.mappedFields,
      }),
      timeout: needsApiKey ? 12000 : undefined,
      actions: needsApiKey
        ? [
          {
            id: 'performer-scraper-open-settings',
            text: t('scraper.open_settings'),
            icon: 'cog-outline',
            action: () => openSceneScraperSettings(),
            hide: true,
          },
        ]
        : undefined,
    })

    if (needsApiKey) {
      openSceneScraperSettings()
    }
  } catch (error) {
    console.error('Failed to create performer scraper meta:', error)
    const detail = getApiErrorMessage(error, '')
    setNotification({
      type: 'error',
      title: t('settings_labels.tools.create_performer_meta'),
      text: detail
        ? `${t('settings_labels.tools.create_performer_meta_failed')}: ${detail}`
        : t('settings_labels.tools.create_performer_meta_failed'),
    })
  }
}

/** Failure toast with a clear reason and settings/quick-setup actions when relevant. */
export function notifyPerformerAutoScrapeFailure({
  result,
  meta,
  t,
  title,
  text,
  type,
}: {
  result: Pick<AutoScrapeTagResult, 'tagName' | 'error' | 'errorDetail'>
  meta?: Meta | null
  t: TranslateFn
  title?: string
  text?: string
  type?: 'warning' | 'error'
}): number {
  const error = result.error || 'unknown_error'
  const isNotFound = error === 'not_found'
  const needsFields = error === 'no_scraper_fields'
  const needsApiKey = error === 'no_api_key'
  const hasMeta = Boolean(meta?.id)

  return setNotification({
    type: type || (isNotFound ? 'warning' : 'error'),
    title: title || t('scraper.auto_scrape_failed'),
    text: text || buildPerformerScrapeFailureText({
      tagName: result.tagName,
      error,
      errorDetail: result.errorDetail,
      t,
    }),
    timeout: needsFields || needsApiKey ? 12000 : undefined,
    actions: [
      ...(needsFields && hasMeta
        ? [
          {
            id: 'performer-scraper-quick-setup',
            text: t('settings_labels.tools.create_performer_meta'),
            icon: 'auto-fix',
            close: true,
            action: () => {
              void runQuickPerformerScraperSetup(meta as Meta, t)
            },
          },
        ]
        : []),
      ...(needsFields || needsApiKey
        ? [
          {
            id: 'performer-scraper-open-settings',
            text: t('scraper.open_settings'),
            icon: 'cog-outline',
            action: () => openSceneScraperSettings(),
            hide: true,
          },
        ]
        : []),
    ],
  })
}
