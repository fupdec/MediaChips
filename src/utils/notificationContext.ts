/** Short, stable object names captured when an operation runs, before state is removed. */
export function notificationContext(values: readonly (string | null | undefined)[]): string {
  const names = [...new Set(values.map(value => value?.replace(/\s+/g, ' ').trim()).filter((value): value is string => Boolean(value)))]
  return names.slice(0, 3).map(name => name.length > 70 ? `${name.slice(0, 69)}…` : name).join(' · ')
    + (names.length > 3 ? ` · +${names.length - 3}` : '')
}
