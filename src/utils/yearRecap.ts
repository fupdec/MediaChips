export interface YearRecapDuration {
  hours: number
  minutes: number
}

/** Seconds → whole hours, or minutes when under an hour. */
export function splitRecapDuration(seconds: number): YearRecapDuration {
  const total = Math.max(Math.floor(Number(seconds) || 0), 0)
  return {hours: Math.floor(total / 3600), minutes: Math.floor((total % 3600) / 60)}
}

/** Maps app locale codes to BCP-47 tags understood by Intl. */
export function recapIntlLocale(locale: string | undefined): string {
  if (locale === 'cn') return 'zh-CN'
  if (locale === 'tw') return 'zh-TW'
  if (locale === 'pt') return 'pt-BR'
  return locale || 'en'
}

/** 1..12 → localized month name. */
export function recapMonthName(month: number, locale: string | undefined): string {
  return new Intl.DateTimeFormat(recapIntlLocale(locale), {month: 'long'})
    .format(new Date(2024, Math.min(Math.max(month, 1), 12) - 1, 1))
}

/** `YYYY-MM-DD` → localized "day month". */
export function recapDayLabel(day: string, locale: string | undefined): string {
  const [year, month, date] = day.split('-').map(Number)
  if (!year || !month || !date) return day
  return new Intl.DateTimeFormat(recapIntlLocale(locale), {day: 'numeric', month: 'long'})
    .format(new Date(year, month - 1, date))
}

/** Bar heights (0..1) for a series; the maximum is always 1, an all-zero series stays flat. */
export function recapBarRatios(values: number[]): number[] {
  const max = Math.max(0, ...values)
  return values.map((value) => (max > 0 ? Math.max(value, 0) / max : 0))
}
