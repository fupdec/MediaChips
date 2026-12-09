import router from '@/router'
import {reloadMetaCatalog} from '@/composable/metaCatalog'
import {setNotification} from '@/services/notificationService'
import {getApiErrorMessage} from '@/types/vue'
import {useSettingsStore} from '@/stores/settings'
import {ensureSceneScraperMeta} from './ensureSceneScraperMeta'

type TranslateFn = (key: string, params?: Record<string, string | number>) => string

export function sceneScraperSettingsQuery(mediaTypeId?: number | null): Record<string, string> {
  const query: Record<string, string> = {
    tab: 'plugins',
    section: 'adult_scraper',
  }
  const id = Number(mediaTypeId)
  if (Number.isFinite(id) && id > 0) {
    query.mediaTypeId = String(id)
  }
  return query
}

export function openSceneScraperSettings(mediaTypeId?: number | null): void {
  void router.push({
    path: '/settings',
    query: sceneScraperSettingsQuery(mediaTypeId),
  })
}

async function runQuickSceneScraperSetup(
  mediaTypeId: number,
  t: TranslateFn,
): Promise<void> {
  // Toast action is already an explicit opt-in — no second confirm dialog.
  try {
    const result = await ensureSceneScraperMeta({
      mediaTypeId,
      t: (key, fallback) => {
        const translated = t(key)
        return translated === key && fallback ? fallback : translated
      },
    })
    void reloadMetaCatalog()

    const needsApiKey = !String(useSettingsStore().tpdbApiKey || '').trim()
    setNotification({
      type: 'success',
      title: t('settings_labels.tools.create_scene_meta_done'),
      text: t('settings_labels.tools.create_scene_meta_summary', {
        created: result.createdFields,
        mapped: result.mappedFields,
      }),
      timeout: needsApiKey ? 12000 : undefined,
      actions: needsApiKey
        ? [
          {
            id: 'scene-scraper-open-settings',
            text: t('scene_scraper.open_settings'),
            icon: 'cog-outline',
            action: () => openSceneScraperSettings(mediaTypeId),
            hide: true,
          },
        ]
        : undefined,
    })

    // New libraries still need the ThePornDB key — land on the scraper page.
    if (needsApiKey) {
      openSceneScraperSettings(mediaTypeId)
    }
  } catch (error) {
    console.error('Failed to create scene scraper meta:', error)
    const detail = getApiErrorMessage(error, '')
    setNotification({
      type: 'error',
      title: t('settings_labels.tools.create_scene_meta'),
      text: detail
        ? `${t('settings_labels.tools.create_scene_meta_failed')}: ${detail}`
        : t('settings_labels.tools.create_scene_meta_failed'),
    })
  }
}

/** Toast for missing scene-scraper field mapping, with quick setup + settings link. */
export function notifySceneScraperNoConfig({
  mediaTypeId,
  t,
  title,
  text,
  type = 'warning',
}: {
  mediaTypeId?: number | null
  t: TranslateFn
  title?: string
  text?: string
  type?: 'warning' | 'error'
}): number {
  const id = Number(mediaTypeId)
  const hasMediaType = Number.isFinite(id) && id > 0

  return setNotification({
    type,
    title: title || t('scene_scraper.auto_scrape_failed'),
    text: text || t('scene_scraper.auto_scrape_error.no_config'),
    timeout: 12000,
    actions: [
      ...(hasMediaType
        ? [
          {
            id: 'scene-scraper-quick-setup',
            text: t('settings_labels.tools.create_scene_meta'),
            icon: 'auto-fix',
            close: true,
            action: () => {
              void runQuickSceneScraperSetup(id, t)
            },
          },
        ]
        : []),
      {
        id: 'scene-scraper-open-settings',
        text: t('scene_scraper.open_settings'),
        icon: 'cog-outline',
        action: () => openSceneScraperSettings(hasMediaType ? id : null),
        hide: true,
      },
    ],
  })
}
