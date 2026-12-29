import type { WatchedFolderEntry } from '@/services/watcherUtils'
import type { WatcherFilesEntry } from '@/types/watcher'

function normalizeWatcherPath(filePath: string): string {
  return String(filePath || '').replace(/\\/g, '/').replace(/\/+$/, '')
}

function pathMatches(left: string, right: string): boolean {
  return normalizeWatcherPath(left).toLowerCase() === normalizeWatcherPath(right).toLowerCase()
}

export function removeWatcherNewPaths(
  entries: WatcherFilesEntry[],
  resolvedPaths: string[],
): WatcherFilesEntry[] {
  if (!resolvedPaths.length || !entries.length) {
    return entries
  }

  return entries.map((entry) => ({
    ...entry,
    files: entry.files.map((group) => ({
      ...group,
      new: group.new.filter((filePath) =>
        !resolvedPaths.some((resolvedPath) => pathMatches(filePath, resolvedPath)),
      ),
    })),
  }))
}

/** Drop reports of folders and media types that are no longer watched, without waiting for the next scan. */
export function pruneWatcherEntries(
  entries: WatcherFilesEntry[],
  folders: WatchedFolderEntry[],
): WatcherFilesEntry[] {
  const typesByFolder = new Map(folders.map((folder) => [
    Number(folder.id),
    new Set(folder.types.map((type) => Number(type.id))),
  ]))
  return entries.flatMap((entry) => {
    const types = typesByFolder.get(Number(entry.folder.id))
    if (!types) return []
    return [{...entry, files: entry.files.filter((group) => types.has(Number(group.type.id)))}]
  })
}
