import type {HeavyTaskKind} from '@shared/heavyTaskConflict'

/** i18n key of a heavy task kind's name. */
export function heavyTaskI18nKey(kind: HeavyTaskKind): string {
  return `heavy_tasks.kinds.${kind.replace(':', '_')}`
}

/**
 * Localized "wait for X" texts. Loads i18n lazily: callers (the tasks store, the stream client)
 * are imported almost everywhere and must not pull i18n in at module load.
 */
export async function heavyTaskBusyTexts(blockedBy: HeavyTaskKind, remote: boolean): Promise<{title: string; text: string}> {
  const [{translate}, {useSettingsStore}] = await Promise.all([
    import('@/utils/translate'),
    import('@/stores/settings'),
  ])
  const locale = (useSettingsStore().locale || 'en') as import('@/utils/translate').Locale
  const task = translate(heavyTaskI18nKey(blockedBy), {}, locale)
  return {
    title: translate('heavy_tasks.busy_title', {}, locale),
    text: translate(remote ? 'heavy_tasks.busy_text_remote' : 'heavy_tasks.busy_text', {task}, locale),
  }
}
