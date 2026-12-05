/**
 * Translate from modules that must not import the i18n setup up front (stores and
 * services that tests load with a mocked vue-i18n). Falls back to `fallback` if
 * the locale module cannot load.
 */
export async function translateLazy(key: string, params: Record<string, unknown> = {}, fallback = key): Promise<string> {
  try {
    const {i18n} = await import('@/i18n/loadLocale')
    return String(i18n.global.t(key, params))
  } catch {
    return fallback
  }
}
