import type {DuplicateFileDeletion} from '@shared/duplicateFileDeletion'

export type DuplicateSide = 'incoming' | 'existing'

export interface DuplicateEntry {
  path: string
  duplicate?: {id?: number, path?: string, parameter?: string, reason?: string}
}

/** Same content is suspected; whether it is really identical is checked before each deletion. */
export function isContentDuplicate(entry: DuplicateEntry): boolean {
  return entry.duplicate?.reason === 'duplicate'
    && ['content_hash', 'oshash', 'basename_filesize'].includes(entry.duplicate.parameter || '')
}

/**
 * Which file to delete and which identical copy stays. One group of copies can be listed several times and in both
 * directions ("a copies b", "b copies a"), so a file is never deleted when its only counterpart goes too.
 */
export function planDuplicateDeletions(entries: DuplicateEntry[], side: DuplicateSide): DuplicateFileDeletion[] {
  const pairs = entries.filter((entry) => isContentDuplicate(entry) && entry.path && entry.duplicate?.path)
  const inLibrary = new Set([
    ...entries.filter((entry) => entry.duplicate?.parameter === 'path').map((entry) => entry.path),
    ...pairs.filter((entry) => entry.duplicate?.id).map((entry) => entry.duplicate!.path!),
  ])

  const candidates: DuplicateFileDeletion[] = []
  for (const {path, duplicate} of pairs) {
    const existing = duplicate!.path!
    // Two cards with the same content are for the duplicate review: here one of them would lose its file.
    if (path === existing || inLibrary.has(path)) continue
    if (side === 'incoming') candidates.push({path, keepPath: existing})
    else if (duplicate!.id) candidates.push({path: existing, keepPath: path, mediaId: duplicate!.id})
  }

  const going = new Set(candidates.map((item) => item.path))
  const planned = new Map<string, DuplicateFileDeletion>()
  for (const item of candidates) {
    if (!going.has(item.keepPath) && !planned.has(item.path)) planned.set(item.path, item)
  }
  return [...planned.values()]
}

/** Drops deleted files from the list; entries that pointed to one now point to the copy that stayed. */
export function removeDeletedDuplicates<T extends DuplicateEntry>(entries: T[], deleted: DuplicateFileDeletion[]): T[] {
  const keptFor = new Map(deleted.map((item) => [item.path, item.keepPath]))
  return entries.flatMap((entry) => {
    if (keptFor.has(entry.path)) return []
    const kept = entry.duplicate?.path ? keptFor.get(entry.duplicate.path) : undefined
    if (!kept) return [entry]
    return kept === entry.path ? [] : [{...entry, duplicate: {...entry.duplicate, path: kept}}]
  })
}
