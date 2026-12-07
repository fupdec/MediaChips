import type {FilterCondition, SqlParamBinder} from '../types/mediaFilter'
import {buildFolderPathLikePatterns} from '../utils/watcherFolderPaths'
import {escapeLikePattern} from './globalSearchMerge'

export function compareNumberSql(
  columnExpr: string,
  cond: FilterCondition,
  valueKey: string,
): string | null {
  const valueExpr = `CAST(${columnExpr} AS REAL)`
  switch (cond) {
    case 'equal':
    case '=':
      return `${valueExpr} = CAST(${valueKey} AS REAL)`
    case 'not equal':
    case '!==':
      return `${valueExpr} != CAST(${valueKey} AS REAL)`
    case 'greater than':
    case '>':
      return `${valueExpr} > CAST(${valueKey} AS REAL)`
    case 'less than':
    case '<':
      return `${valueExpr} < CAST(${valueKey} AS REAL)`
    case 'greater than or equal':
    case '>=':
      return `${valueExpr} >= CAST(${valueKey} AS REAL)`
    case 'less than or equal':
    case '<=':
      return `${valueExpr} <= CAST(${valueKey} AS REAL)`
    default:
      return null
  }
}

export function buildDateComparison(
  columnExpr: string,
  cond: FilterCondition,
  value: unknown,
  nextParam: SqlParamBinder,
): string | null {
  const valueKey = nextParam(value)
  // The date picker supplies a calendar day, not an exact midnight timestamp:
  // compare whole days, so "greater than Jul 6" excludes Jul 6 20:07 and
  // "less than or equal Jul 6" includes it. Timestamps are stored in UTC, so
  // their day is taken in local time (what the user saw when editing at 23:30);
  // plain YYYY-MM-DD values (date fields) are already calendar days.
  const dayOnly = typeof value === 'string' && /^\d{4}-\d{2}-\d{2}$/.test(value)
  const columnDay = `date(${columnExpr}, CASE WHEN length(${columnExpr}) > 10 THEN 'localtime' ELSE '+0 days' END)`
  const columnTime = dayOnly ? columnDay : `CAST(strftime('%s', ${columnExpr}) AS INTEGER)`
  const filterTime = dayOnly ? `date(${valueKey})` : `CAST(strftime('%s', ${valueKey}) AS INTEGER)`

  switch (cond) {
    case 'equal':
    case '=':
      return `${columnTime} = ${filterTime}`
    case 'not equal':
    case '!==':
      return `${columnTime} != ${filterTime}`
    case 'greater than':
    case '>':
      return `${columnTime} > ${filterTime}`
    case 'less than':
    case '<':
      return `${columnTime} < ${filterTime}`
    case 'greater than or equal':
    case '>=':
      return `${columnTime} >= ${filterTime}`
    case 'less than or equal':
    case '<=':
      return `${columnTime} <= ${filterTime}`
    default:
      return null
  }
}

export function stringFilterValue(val: unknown): string {
  if (Array.isArray(val)) return String(val[0] ?? '')
  return String(val ?? '')
}

/** singleRead is for scalar metadata lookups; entity-column predicates keep index-friendly shapes. */
export function buildStringComparison(
  columnExpr: string,
  cond: FilterCondition,
  val: unknown,
  nextParam: SqlParamBinder,
  options: {singleRead?: boolean} = {},
): string | null {
  const singleRead = options.singleRead === true
  if (cond === 'is null') {
    if (singleRead) return `COALESCE(${columnExpr}, '') = ''`
    return `(${columnExpr} IS NULL OR ${columnExpr} = '')`
  }
  if (cond === 'not null') {
    if (singleRead) return `COALESCE(${columnExpr}, '') != ''`
    return `(${columnExpr} IS NOT NULL AND ${columnExpr} != '')`
  }
  if (cond === 'regex') {
    const patternKey = nextParam(stringFilterValue(val))
    return `regexp(${patternKey}, ${columnExpr})`
  }

  if (cond === 'equal' || cond === '=') {
    const valueKey = nextParam(stringFilterValue(val))
    return `mc_lower(${columnExpr}) = mc_lower(${valueKey})`
  }
  if (cond === 'not equal' || cond === '!==') {
    const valueKey = nextParam(stringFilterValue(val))
    if (singleRead) return `COALESCE(mc_lower(${columnExpr}) != mc_lower(${valueKey}), 1)`
    return `(${columnExpr} IS NULL OR mc_lower(${columnExpr}) != mc_lower(${valueKey}))`
  }

  if (cond === 'under folder') {
    const patterns = buildFolderPathLikePatterns(stringFilterValue(val))
    if (!patterns.length) return '0 = 1'
    const clauses = patterns.map((pattern) => `${columnExpr} LIKE ${nextParam(pattern)} ESCAPE '\\'`)
    return `(${clauses.join(' OR ')})`
  }

  if (cond === 'starts with') {
    const prefix = stringFilterValue(val).toLowerCase().trim()
    if (!prefix) return '0 = 1'
    const patternKey = nextParam(`${escapeLikePattern(prefix)}%`)
    return `mc_lower(${columnExpr}) LIKE ${patternKey} ESCAPE '\\'`
  }

  const normalized = stringFilterValue(val).toLowerCase().trim()
  // mc_lower: SQLite LOWER/LIKE fold only ASCII; escape so "50%" or "a_b" match literally.
  const patternKey = nextParam(`%${escapeLikePattern(normalized)}%`)
  // LIKE stops at NUL, so such patterns still need the explicit emptiness guards.
  const singleReadLike = singleRead && !normalized.includes('\0')

  // An empty value contains nothing (same as the "empty" condition), even for an empty search text.
  if (cond === 'includes' || cond === 'like') {
    if (singleReadLike) {
      return normalized
        ? `mc_lower(${columnExpr}) LIKE ${patternKey} ESCAPE '\\'`
        : `${columnExpr} != ''`
    }
    return `(${columnExpr} != '' AND mc_lower(${columnExpr}) LIKE ${patternKey} ESCAPE '\\')`
  }
  if (cond === 'excludes' || cond === 'not like') {
    if (singleReadLike) {
      return normalized
        ? `COALESCE(mc_lower(${columnExpr}) NOT LIKE ${patternKey} ESCAPE '\\', 1)`
        : `COALESCE(${columnExpr}, '') = ''`
    }
    return `(${columnExpr} IS NULL OR ${columnExpr} = '' OR mc_lower(${columnExpr}) NOT LIKE ${patternKey} ESCAPE '\\')`
  }

  return null
}
