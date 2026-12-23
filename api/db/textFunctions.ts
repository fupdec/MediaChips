import type Database from 'better-sqlite3'
import {parseCountries} from '../utils/country'
import {naturalSortKey} from '../../shared/naturalSort'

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

/**
 * Whether a stored tag country list holds `name`. Parsed like the JS filter, so names that
 * contain a comma ("Korea, Republic of") are one country and "Congo" does not match
 * "Congo, The Democratic Republic of the".
 */
export function countryListHas(stored: unknown, name: unknown): boolean {
  if (stored == null || name == null || name === '') return false
  return parsedCountries(String(stored)).includes(String(name))
}

export function countryListCount(stored: unknown): number {
  return stored == null ? 0 : parsedCountries(String(stored)).length
}

const COUNTRY_CACHE_LIMIT = 512
const countryCache = new Map<string, string[]>()

/** Legacy comma lists are parsed against every known name; a filter asks about the same few lists per row. */
function parsedCountries(stored: string): string[] {
  const cached = countryCache.get(stored)
  if (cached) return cached
  const parsed = parseCountries(stored)
  if (countryCache.size >= COUNTRY_CACHE_LIMIT) countryCache.delete(countryCache.keys().next().value as string)
  countryCache.set(stored, parsed)
  return parsed
}

/**
 * Text helpers used by filters: `mc_lower(text)`, `regexp(pattern, text)` (also backs the
 * REGEXP operator), `mc_country_has(country, name)` and `mc_country_count(country)`.
 */
export function registerTextFunctions(sqlite: Database.Database): void {
  const key = sqlite as object
  if (REGISTERED.has(key)) return
  sqlite.function('mc_natural_sort', {deterministic: true}, naturalSortKey)
  sqlite.function('mc_lower', {deterministic: true}, (value: unknown) => unicodeLower(value))
  sqlite.function('regexp', {deterministic: true}, (pattern: unknown, value: unknown) => (
    matchesFilterRegex(pattern, value) ? 1 : 0
  ))
  sqlite.function('mc_country_has', {deterministic: true}, (stored: unknown, name: unknown) => (
    countryListHas(stored, name) ? 1 : 0
  ))
  sqlite.function('mc_country_count', {deterministic: true}, (stored: unknown) => countryListCount(stored))
  REGISTERED.add(key)
}
