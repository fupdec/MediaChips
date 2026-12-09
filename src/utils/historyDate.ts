/** Only date fields are formatted; date-like titles and chip text stay verbatim. */
export function historyDate(value: unknown, field: string | undefined, locale: string): string | null {
  if (!['mediaCreatedAt', 'deletedAt'].includes(field ?? '') || typeof value !== 'string') return null
  if (!/^\d{4}-\d{2}-\d{2}T/.test(value) || !Number.isFinite(Date.parse(value))) return null
  const dateLocale = locale === 'cn' ? 'zh-CN' : locale === 'tw' ? 'zh-TW' : locale
  return new Intl.DateTimeFormat(dateLocale, {
    year: 'numeric', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', second: '2-digit',
  }).format(new Date(value))
}
