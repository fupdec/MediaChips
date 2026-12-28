export interface MissingFileFolder {
  folder: string
  count: number
  paths: string[]
  canRestore: boolean
}

export interface FileAvailabilityResult {
  total: number
  processed: number
  available: number
  availableCopies: number
  missing: number
  remote: number
}

export interface MissingMediaCard {
  id: number
  path: string
  disconnectedDrive?: string
}

export interface DisconnectedDrive {
  drive: string
  count: number
}

export interface MissingMediaStatus {
  library: string
  id: number
  path: string
  state: 'missing' | 'available' | 'changed'
  disconnectedDrive?: string
}

export interface TrashedMissingMedia {
  id: number
  path: string
  deletedAt: string
}

export interface TrashMissingMediaResult {
  trashed: TrashedMissingMedia[]
  skipped: MissingMediaCard[]
}

export interface FileAvailabilityReport extends FileAvailabilityResult {
  folders: MissingFileFolder[]
  folderCount: number
  stopped: boolean
  restore?: {folder: string}
  /** Every missing card, including those beyond the displayed folder samples. */
  missingCards?: MissingMediaCard[]
  disconnectedDrives?: DisconnectedDrive[]
  library?: string
}

export type FileAvailabilityEvent =
  | ({type: 'progress'} & FileAvailabilityResult)
  | ({type: 'complete'} & FileAvailabilityReport)
  | {type: 'error'; message?: string}

export function missingFileFolder(filePath: string): Pick<MissingFileFolder, 'folder' | 'canRestore'> {
  const archive = filePath.search(/\.zip!\//i)
  const actual = archive >= 0 ? filePath.slice(0, archive + 4) : filePath
  const windows = /^[a-z]:[\\/]/i.test(actual) || actual.startsWith('\\\\')
  const index = windows
    ? Math.max(actual.lastIndexOf('/'), actual.lastIndexOf('\\'))
    : actual.lastIndexOf('/')
  if (index < 0) return {folder: '', canRestore: false}
  let folder = actual.slice(0, index)
  if (index === 0) folder = '/'
  else if (windows && /^[a-z]:$/i.test(folder)) folder += actual[index]
  const canRestore = Boolean(folder) && !/^[\\/]+$/.test(folder)
    && (folder.startsWith('/') || windows)
  return {folder, canRestore}
}

/** Rebuild the grouped report after cards are moved to Trash or restored. */
export function withMissingMediaCards(report: FileAvailabilityReport, cards: MissingMediaCard[]): FileAvailabilityReport {
  const folders = new Map<string, MissingFileFolder>()
  const drives = new Map<string, DisconnectedDrive>()
  for (const card of cards) {
    const location = missingFileFolder(card.path)
    let folder = folders.get(location.folder)
    if (!folder) {
      folder = {...location, count: 0, paths: []}
      folders.set(location.folder, folder)
    }
    folder.count++
    if (folder.paths.length < 5) folder.paths.push(card.path)
    if (card.disconnectedDrive) {
      const drive = drives.get(card.disconnectedDrive)
      if (drive) drive.count++
      else drives.set(card.disconnectedDrive, {drive: card.disconnectedDrive, count: 1})
    }
  }
  const difference = cards.length - report.missing
  const next: FileAvailabilityReport = {
    ...report,
    missingCards: cards,
    disconnectedDrives: [...drives.values()],
    missing: cards.length,
    total: report.total + difference,
    processed: report.processed + difference,
    folders: [...folders.values()]
      .sort((a, b) => b.count - a.count || a.folder.localeCompare(b.folder))
      .slice(0, 100),
    folderCount: folders.size,
  }
  if ([...folders.values()].some(folder => folder.canRestore)) {
    next.restore = {folder: commonMissingFileFolder(folders.values())}
  } else {
    delete next.restore
  }
  return next
}

interface ParsedFolder {
  root: string
  parts: string[]
  separator: string
  windows: boolean
}

function parseFolder(value: string): ParsedFolder | null {
  if (/^[a-z]:[\\/]/i.test(value)) {
    const separator = value[2] === '/' ? '/' : '\\'
    return {root: value.slice(0, 2) + separator, parts: value.slice(3).split(/[\\/]/).filter(Boolean), separator, windows: true}
  }
  if (value.startsWith('\\\\')) {
    const parts = value.slice(2).split(/[\\/]/).filter(Boolean)
    if (parts.length < 2) return null
    return {root: `\\\\${parts[0]}\\${parts[1]}\\`, parts: parts.slice(2), separator: '\\', windows: true}
  }
  if (value.startsWith('/') && !/^[\\/]+$/.test(value)) {
    return {root: '/', parts: value.split('/').filter(Boolean), separator: '/', windows: false}
  }
  return null
}

/** Find the folder shared by all restorable missing files, without using the filesystem root. */
export function commonMissingFileFolder(folders: Iterable<MissingFileFolder>): string {
  let common: ParsedFolder | null = null
  let original = ''
  let identical = true
  for (const folder of folders) {
    if (!folder.canRestore) continue
    const parsed = parseFolder(folder.folder)
    if (!parsed) return ''
    if (!common) {
      common = parsed
      original = folder.folder
      continue
    }
    if (folder.folder !== original) identical = false
    const equal = (a: string, b: string) => common!.windows
      ? a.replace(/\\/g, '/').toLowerCase() === b.replace(/\\/g, '/').toLowerCase()
      : a === b
    if (common.windows !== parsed.windows || !equal(common.root, parsed.root)) return ''
    let length = 0
    while (length < common.parts.length && length < parsed.parts.length && equal(common.parts[length]!, parsed.parts[length]!)) length++
    common.parts = common.parts.slice(0, length)
  }
  if (!common) return ''
  if (identical) return original
  if (!common.parts.length) {
    if (/^[a-z]:/i.test(common.root)) return common.root
    if (common.root.startsWith('\\\\')) return common.root.slice(0, -1)
    return ''
  }
  return common.root + common.parts.join(common.separator)
}

export function availabilityFolderLabel(folder: string, common = ''): {name: string; parent: string} {
  const parsed = parseFolder(folder)
  if (!parsed) return {name: folder, parent: ''}
  if (folder === common) return {name: parsed.parts[parsed.parts.length - 1] || folder, parent: ''}
  const base = common ? parseFolder(common) : null
  let parts = parsed.parts
  let root = parsed.root
  if (base && base.windows === parsed.windows) {
    const normalize = (value: string) => base.windows ? value.replace(/\\/g, '/').toLowerCase() : value
    if (normalize(base.root) === normalize(parsed.root)
      && base.parts.length < parsed.parts.length
      && base.parts.every((part, index) => normalize(part) === normalize(parsed.parts[index]!))) {
      parts = parsed.parts.slice(base.parts.length)
      root = ''
    }
  }
  if (!parts.length) return {name: folder, parent: ''}
  const parents = parts.slice(0, -1)
  let parent = root + parents.join(parsed.separator)
  if (parents.length && parent && !/[\\/]$/.test(parent)) parent += parsed.separator
  return {name: parts[parts.length - 1]!, parent}
}

export function availabilityFileName(file: string, folder: string): string {
  if (folder && file.startsWith(folder)) {
    const rest = file.slice(folder.length)
    if (/[\\/]$/.test(folder) && rest) return rest
    if (/^[\\/]/.test(rest)) return rest.slice(1)
  }
  return file
}
