import type {SimilarityEvidence} from '@shared/duplicateSimilarity'

export const DUPLICATE_GROUP_SORTS = ['default', 'accuracy', 'count', 'size', 'resolution', 'name'] as const
export type DuplicateGroupSort = typeof DUPLICATE_GROUP_SORTS[number]
export type DuplicateGroupSortDir = 'asc' | 'desc'

type SortableItem = {
  id: number | string
  name?: string | null
  basename?: string | null
  filesize?: number | null
  width?: number | null
  height?: number | null
}

export type SortableDuplicateGroup = {
  key: string
  items: SortableItem[]
  similarity?: SimilarityEvidence[]
  confidence?: 'confident' | 'possible'
  matches?: Array<{confidence: 'confident' | 'possible', matchingTiles?: number}>
}

/** Frames compared per pair by the visual matcher; a match without a tile count counts as all of them. */
const VISUAL_TILES = 9

/**
 * How sure the search is that the group really is one file, 0..100, or null when the mode has no such measure
 * (grouping by name, size, …). The weakest pair decides: one shaky match makes the whole group doubtful.
 * The mean is a tie-breaker, so a group of exact copies with one 95% version ranks below one with a 99% version.
 */
export function duplicateGroupAccuracy(group: SortableDuplicateGroup): {min: number, mean: number} | null {
  if (group.similarity?.length) {
    const scores = group.similarity.map(match => match.eligible ? match.score : 0)
    return {min: Math.min(...scores), mean: scores.reduce((sum, value) => sum + value, 0) / scores.length}
  }
  if (group.matches?.length) {
    const scores = group.matches.map(match =>
      (match.confidence === 'possible' ? 0 : 50) + 50 * Math.min(match.matchingTiles ?? VISUAL_TILES, VISUAL_TILES) / VISUAL_TILES)
    return {min: Math.min(...scores), mean: scores.reduce((sum, value) => sum + value, 0) / scores.length}
  }
  if (group.confidence) return group.confidence === 'possible' ? {min: 50, mean: 50} : {min: 100, mean: 100}
  return null
}

const totalSize = (group: SortableDuplicateGroup) => group.items.reduce((sum, item) => sum + (Number(item.filesize) || 0), 0)
const maxPixels = (group: SortableDuplicateGroup) =>
  Math.max(0, ...group.items.map(item => (Number(item.width) || 0) * (Number(item.height) || 0)))
const groupName = (group: SortableDuplicateGroup) =>
  String(group.items[0]?.name || group.items[0]?.basename || '')

/** Value per group for one sort; null sorts last in either direction. */
function sortValue(group: SortableDuplicateGroup, sort: Exclude<DuplicateGroupSort, 'default' | 'name'>): number[] | null {
  if (sort === 'accuracy') {
    const accuracy = duplicateGroupAccuracy(group)
    return accuracy ? [accuracy.min, accuracy.mean] : null
  }
  if (sort === 'count') return [group.items.length]
  if (sort === 'size') return [totalSize(group)]
  const pixels = maxPixels(group)
  return pixels > 0 ? [pixels] : null
}

function compareTuples(a: number[], b: number[]): number {
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    const diff = (a[i] ?? 0) - (b[i] ?? 0)
    if (diff) return diff
  }
  return 0
}

/** Sorted copy of the groups; equal groups keep the search order, so 'default' is the search order itself. */
export function sortDuplicateGroups<T extends SortableDuplicateGroup>(groups: readonly T[], sort: DuplicateGroupSort, dir: DuplicateGroupSortDir, locale?: string): T[] {
  if (sort === 'default') return dir === 'asc' ? [...groups] : [...groups].reverse()
  const sign = dir === 'asc' ? 1 : -1
  if (sort === 'name') {
    const collator = new Intl.Collator(locale, {numeric: true, sensitivity: 'base'})
    return groups
      .map((group, index) => ({group, index, name: groupName(group)}))
      .sort((a, b) => (!a.name || !b.name ? Number(!a.name) - Number(!b.name) : sign * collator.compare(a.name, b.name)) || a.index - b.index)
      .map(entry => entry.group)
  }
  return groups
    .map((group, index) => ({group, index, value: sortValue(group, sort)}))
    .sort((a, b) => {
      if (!a.value || !b.value) return Number(!a.value) - Number(!b.value) || a.index - b.index
      return sign * compareTuples(a.value, b.value) || a.index - b.index
    })
    .map(entry => entry.group)
}

/** Direction a sort starts in when picked: best matches, biggest groups and files first; names A→Z. */
export function defaultDuplicateGroupSortDir(sort: DuplicateGroupSort): DuplicateGroupSortDir {
  return sort === 'name' || sort === 'default' ? 'asc' : 'desc'
}
