import {ref} from 'vue'
import {cloneFilters} from '@/utils/filterClone'
import {emptyQuickFilter, normalizeQuickFilter, type QuickFilterState} from '@/utils/quickFilters'
import type {FilterObject} from '@/types/common'

export interface LibraryRevealRequest {
  token: number
  mediaId: number
  mediaTypeId: number
}

export interface LibraryViewSnapshot {
  filters: FilterObject[]
  filtersJoin: 'and' | 'or'
  quick: QuickFilterState
  listScopeIds: number[] | null
  listScope: unknown
  findDuplicates: boolean
}

export const libraryRevealRequest = ref<LibraryRevealRequest | null>(null)
export const libraryRevealReturn = ref<LibraryViewSnapshot | null>(null)

let revealSeq = 0

export function beginLibraryReveal(mediaId: number, mediaTypeId: number): number {
  revealSeq += 1
  libraryRevealRequest.value = {token: revealSeq, mediaId, mediaTypeId}
  return revealSeq
}

export function cancelLibraryReveal(token?: number) {
  if (token != null && libraryRevealRequest.value?.token !== token) return
  libraryRevealRequest.value = null
}

export function isLibraryRevealCurrent(token: number): boolean {
  return libraryRevealRequest.value?.token === token
}

export function indexOfMediaId(ids: Array<number | string>, mediaId: number): number {
  return ids.findIndex((id) => Number(id) === Number(mediaId))
}

export function pageForMediaIndex(index: number, limit: number): number {
  const size = Math.max(1, Math.floor(Number(limit) || 1))
  return Math.floor(Math.max(0, index) / size) + 1
}

export function mediaRowIsGone(row: {id?: unknown; deletedAt?: unknown} | null | undefined): boolean {
  if (!row || row.id == null) return true
  const deleted = row.deletedAt
  return deleted != null && String(deleted) !== ''
}

export function snapshotLibraryView(source: {
  filters?: FilterObject[] | null
  filtersJoin?: string | null
  quick?: Partial<QuickFilterState> | null
  listScopeIds?: number[] | null
  listScope?: unknown
  find_duplicates?: boolean
}): LibraryViewSnapshot {
  return {
    filters: cloneFilters(source.filters),
    filtersJoin: source.filtersJoin === 'or' ? 'or' : 'and',
    quick: normalizeQuickFilter(source.quick),
    listScopeIds: source.listScopeIds ? [...source.listScopeIds] : null,
    listScope: source.listScope ?? null,
    findDuplicates: Boolean(source.find_duplicates),
  }
}

export function emptyLibraryView(): LibraryViewSnapshot {
  return {
    filters: [],
    filtersJoin: 'and',
    quick: emptyQuickFilter(),
    listScopeIds: null,
    listScope: null,
    findDuplicates: false,
  }
}
