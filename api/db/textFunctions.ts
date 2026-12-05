import type Database from 'better-sqlite3'

const REGISTERED = new WeakSet<object>()
const REGEX_CACHE_LIMIT = 64
const regexCache = new Map<string, RegExp | null>()

/** Case-insensitive regex, or null when the user typed an invalid pattern. */
export function compileFilterRegex(pattern: string): RegExp | null {
  if (regexCache.has(pattern)) return regexCache.get(pattern) ?? null
  let compiled: RegExp | null
  try {
    compiled = new RegExp(pattern, 'i')
  } catch {
    compiled = null
  }
  if (regexCache.size >= REGEX_CACHE_LIMIT) regexCache.delete(regexCache.keys().next().value as string)
  regexCache.set(pattern, compiled)
  return compiled
}

export function matchesFilterRegex(pattern: unknown, value: unknown): boolean {
  if (value == null) return false
  const regex = compileFilterRegex(String(pattern ?? ''))
  return regex ? regex.test(String(value)) : false
}

/** Unicode lower-case: SQLite's LOWER() and LIKE fold only ASCII, so "Отпуск" never matched "отпуск". */
export function unicodeLower(value: unknown): string | null {
  return value == null ? null : String(value).toLowerCase()
}

/** Text helpers used by filters: `mc_lower(text)` and `regexp(pattern, text)` (also backs the REGEXP operator). */
export function registerTextFunctions(sqlite: Database.Database): void {
  const key = sqlite as object
  if (REGISTERED.has(key)) return
  sqlite.function('mc_lower', {deterministic: true}, (value: unknown) => unicodeLower(value))
  sqlite.function('regexp', {deterministic: true}, (pattern: unknown, value: unknown) => (
    matchesFilterRegex(pattern, value) ? 1 : 0
  ))
  REGISTERED.add(key)
}
