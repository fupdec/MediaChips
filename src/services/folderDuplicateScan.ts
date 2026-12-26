import {typedApi} from '@/services/typedApi'

export interface FolderDuplicateEntry {
  path: string
  duplicate: {parameter: string; path: string; id?: number; reason: 'duplicate'}
}

interface ScanOptions {
  folders: string[]
  excluded: string[]
  /** Every type is scanned on its own: extensions and library cards are matched per type. */
  mediaTypeIds: number[]
  signal: AbortSignal
  onProgress: (progress: {processed: number; total: number; percent: number; phase: string; current: string}) => void
  onDuplicates: (entries: FolderDuplicateEntry[]) => void
}

/** Looks for files that are already in the library or repeat inside the folders. */
export async function scanFolderDuplicatesByType(options: ScanOptions): Promise<void> {
  const {folders, excluded, mediaTypeIds, signal, onProgress, onDuplicates} = options
  // Types may share an extension, so one file can be listed for several of them.
  const reported = new Set<string>()
  for (const [index, mediaTypeId] of mediaTypeIds.entries()) {
    if (signal.aborted) return
    await typedApi.streamScanFolderDuplicates({folders, excluded, mediaTypeId}, {signal}, (event) => {
      if (event.type === 'error') throw new Error(String(event.message || 'Folder duplicate scan failed'))
      if (event.type === 'progress') {
        const processed = Number(event.processed || 0)
        const total = Number(event.total || 0)
        const share = total ? Math.min(processed / total, 1) : 0
        onProgress({
          processed, total, percent: (index + share) / mediaTypeIds.length * 100,
          phase: String(event.phase || ''), current: String(event.current || ''),
        })
      }
      if (event.type === 'complete') {
        onDuplicates(toEntries(event).filter((entry) => {
          const key = JSON.stringify([entry.path, entry.duplicate.path])
          return !reported.has(key) && Boolean(reported.add(key))
        }))
      }
    })
  }
}

function toEntries(event: Record<string, unknown>): FolderDuplicateEntry[] {
  const inLibrary = Array.isArray(event.inLibrary)
    ? event.inLibrary as Array<{path: string; libraryPath: string; libraryId: number; parameter: string}> : []
  const withinFolder = Array.isArray(event.withinFolder) ? event.withinFolder as Array<{paths?: string[]}> : []
  return [
    ...inLibrary.map((item) => ({
      path: item.path,
      duplicate: {parameter: item.parameter, path: item.libraryPath, id: item.libraryId, reason: 'duplicate' as const},
    })),
    ...withinFolder.flatMap(({paths = []}) => paths.slice(1).map((path) => ({
      path, duplicate: {parameter: 'basename_filesize', path: paths[0], reason: 'duplicate' as const},
    }))),
  ]
}
