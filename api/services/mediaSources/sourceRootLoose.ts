import type {IndexedFile} from './sourceRootCloud'

export type LooseMatch =
  | {status: 'matched'; entry: IndexedFile}
  | {status: 'missing' | 'occupied' | 'ambiguous'}
  | {status: 'size_mismatch'; entry: IndexedFile}

/** File systems and providers disagree on letter case and Unicode composition of the same name. */
const looseKey = (value: string) => value.normalize('NFC').toLowerCase()
const baseName = (relativePath: string) => relativePath.slice(relativePath.lastIndexOf('/') + 1)

function group(entries: IndexedFile[], keyOf: (entry: IndexedFile) => string) {
  const groups = new Map<string, IndexedFile[]>()
  for (const entry of entries) {
    const key = looseKey(keyOf(entry))
    const list = groups.get(key)
    if (list) list.push(entry)
    else groups.set(key, [entry])
  }
  return groups
}

/** Number of trailing path segments shared by two relative paths, so a moved subfolder still wins over a namesake. */
export function sharedTail(left: string, right: string) {
  const a = looseKey(left).split('/').reverse()
  const b = looseKey(right).split('/').reverse()
  let count = 0
  while (count < a.length && count < b.length && a[count] === b[count]) count++
  return count
}

export function createLooseMatcher(entries: IndexedFile[]) {
  const byPath = group(entries, entry => entry.relativePath)
  const byName = group(entries, entry => baseName(entry.relativePath))

  return {
    /** Same relative path up to letter case and Unicode form. The size may differ, but an empty file is never a match. */
    byPath(relativePath: string, size: number, usable: (entry: IndexedFile) => boolean): LooseMatch {
      const found = (byPath.get(looseKey(relativePath)) || []).filter(entry => entry.file.size > 0)
      if (!found.length) return {status: 'missing'}
      const sized = found.filter(entry => entry.file.size === size)
      const free = (sized.length ? sized : found).filter(usable)
      if (!free.length) return {status: 'occupied'}
      return free.length === 1 ? {status: 'matched', entry: free[0]} : {status: 'ambiguous'}
    },
    /** Same file name in any folder. A name alone is weak evidence, so the size must be known and equal. */
    byName(relativePath: string, size: number, usable: (entry: IndexedFile) => boolean): LooseMatch {
      const named = byName.get(looseKey(baseName(relativePath))) || []
      if (!named.length) return {status: 'missing'}
      const sized = named.filter(entry => size > 0 && entry.file.size === size)
      if (!sized.length) return named.length === 1 ? {status: 'size_mismatch', entry: named[0]} : {status: 'missing'}
      const free = sized.filter(usable)
      if (!free.length) return {status: 'occupied'}
      const best = Math.max(...free.map(entry => sharedTail(entry.relativePath, relativePath)))
      const closest = free.filter(entry => sharedTail(entry.relativePath, relativePath) === best)
      return closest.length === 1 ? {status: 'matched', entry: closest[0]} : {status: 'ambiguous'}
    },
  }
}
