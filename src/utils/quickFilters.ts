import type {FilterObject} from '@/types/common'
import {getFilterObject} from '@/services/formatUtils'

/**
 * Quick filters: the most common conditions (search, rating, favorite, added date, duration) as
 * simple controls on top of the filter list. They live apart from the filter rows and presets and
 * are merged into the list request as extra AND conditions.
 */
export type QuickScope = 'path' | 'name'
export type QuickListType = 'media' | 'tag'

export interface QuickFilterState {
  text: string
  /** Media only: `path` matches folders and file name, `name` only the name. Tags always match the name. */
  scope: QuickScope
  /** Seconds; null means no bound. Media only. */
  durationMin: number | null
  durationMax: number | null
  /** Minimum rating (1–5); null means any. */
  ratingMin: number | null
  favorite: boolean
  /** Media only: never played. */
  unwatched: boolean
  /** Added to the library within the last N days; null means any time. */
  addedDays: number | null
}

export const QUICK_ADDED_DAYS = [7, 30, 365] as const

export function emptyQuickFilter(): QuickFilterState {
  return {
    text: '', scope: 'path', durationMin: null, durationMax: null,
    ratingMin: null, favorite: false, unwatched: false, addedDays: null,
  }
}

/** Fill in fields a partially stored state may lack. */
export function normalizeQuickFilter(quick: Partial<QuickFilterState> | null | undefined): QuickFilterState {
  return {...emptyQuickFilter(), ...(quick ?? {})}
}

function isQuickType(type: unknown): type is QuickListType {
  return type === 'media' || type === 'tag'
}

export function isQuickFilterActive(
  quick: QuickFilterState | null | undefined,
  type: QuickListType = 'media',
): boolean {
  if (!quick) return false
  return buildQuickFilterRows(quick, type).length > 0
}

/** Number of quick conditions that are applied to the list right now. */
export function quickFilterCount(
  quick: QuickFilterState | null | undefined,
  type: string | undefined,
  filters: FilterObject[],
  filtersJoin: string,
): number {
  if (!quick || !isQuickType(type) || quickFiltersBlockedByOr(filters, filtersJoin)) return 0
  return buildQuickFilterRows(quick, type).length
}

const isActiveRow = (filter: FilterObject) => filter.active !== false && !filter.removed

/**
 * With OR between rows the extra conditions cannot be ANDed on, so the quick filters are
 * unavailable while two or more rows are active in OR mode.
 */
export function quickFiltersBlockedByOr(filters: FilterObject[], filtersJoin: string): boolean {
  return filtersJoin === 'or' && filters.filter(isActiveRow).length >= 2
}

function dayKey(date: Date): string {
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`
}

export function buildQuickFilterRows(
  quick: QuickFilterState,
  type: QuickListType = 'media',
  now: Date = new Date(),
): FilterObject[] {
  const rows: FilterObject[] = []
  const text = quick.text.trim()
  if (text) {
    rows.push(getFilterObject({
      param: type === 'media' && quick.scope === 'path' ? 'path' : 'name',
      type: 'string',
      cond: 'includes',
      val: text,
      active: true,
    }))
  }
  if (quick.ratingMin != null && quick.ratingMin > 0) {
    rows.push(getFilterObject({param: 'rating', type: 'number', cond: '>=', val: quick.ratingMin, active: true}))
  }
  if (quick.favorite) {
    rows.push(getFilterObject({param: 'favorite', type: 'boolean', cond: '=', val: true, active: true}))
  }
  if (quick.addedDays != null && quick.addedDays > 0) {
    const since = new Date(now)
    since.setDate(since.getDate() - quick.addedDays)
    rows.push(getFilterObject({param: 'createdAt', type: 'date', cond: '>=', val: dayKey(since), active: true}))
  }
  if (type === 'media') {
    if (quick.unwatched) {
      rows.push(getFilterObject({param: 'views', type: 'number', cond: '<=', val: 0, active: true}))
    }
    if (quick.durationMin != null && quick.durationMin > 0) {
      rows.push(getFilterObject({param: 'duration', type: 'number', cond: '>=', val: quick.durationMin, active: true}))
    }
    if (quick.durationMax != null) {
      rows.push(getFilterObject({param: 'duration', type: 'number', cond: '<=', val: quick.durationMax, active: true}))
    }
  }
  return rows
}

export function removeQuickCondition(quick: QuickFilterState, row: FilterObject): QuickFilterState {
  const next = {...quick}
  switch (row.param) {
    case 'path':
    case 'name': next.text = ''; break
    case 'rating': next.ratingMin = null; break
    case 'favorite': next.favorite = false; break
    case 'createdAt': next.addedDays = null; break
    case 'views': next.unwatched = false; break
    case 'duration':
      if (row.cond === '>=') next.durationMin = null
      else next.durationMax = null
  }
  return next
}

interface RequestFilterSource {
  type?: string
  filters: FilterObject[]
  filtersJoin: 'and' | 'or'
  quick?: QuickFilterState | null
}

/** The filters and join mode to send to the API: the filter rows plus the quick conditions. */
export function resolveRequestFilters(source: RequestFilterSource): {filters: FilterObject[]; filtersJoin: 'and' | 'or'} {
  const {filters, filtersJoin, quick, type} = source
  const plain = {filters, filtersJoin}
  if (!isQuickType(type) || !quick) return plain
  if (quickFiltersBlockedByOr(filters, filtersJoin)) return plain
  const rows = buildQuickFilterRows(quick, type)
  if (!rows.length) return plain
  // At most one active row: the join mode does not matter, so AND keeps the quick rows required.
  return {filters: [...filters, ...rows], filtersJoin: 'and'}
}
