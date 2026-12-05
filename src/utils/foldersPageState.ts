import type {PresenceFilter} from '@shared/unifiedFolderBrowse'

/** Folders page settings and last location, kept per browser profile. */
export const FOLDERS_PAGE_STORAGE_KEY = 'mediachips:folders-page-state'

export type FoldersViewMode = 'cards' | 'icons' | 'list'

export type FoldersPageState = {
  presenceFilter?: PresenceFilter
  browseMode?: 'library' | 'filesystem'
  /** @deprecated prefer viewMode */
  listMode?: boolean
  viewMode?: FoldersViewMode
  showFiltersPanel?: boolean
  path?: string | null
  libraryPath?: string | null
  filesystemPath?: string
}

function storage(): Storage | null {
  return typeof window === 'undefined' ? null : window.localStorage
}

export function readFoldersPageState(): FoldersPageState {
  try {
    const raw = storage()?.getItem(FOLDERS_PAGE_STORAGE_KEY)
    if (!raw) return {}
    const value = JSON.parse(raw) as FoldersPageState
    return value && typeof value === 'object' && !Array.isArray(value) ? value : {}
  } catch {
    return {}
  }
}

export function writeFoldersPageState(patch: Partial<FoldersPageState>): void {
  try {
    storage()?.setItem(FOLDERS_PAGE_STORAGE_KEY, JSON.stringify({...readFoldersPageState(), ...patch}))
  } catch {
    // Storage can be unavailable in restricted browser contexts.
  }
}

/** Older versions only stored `listMode`; anything unknown falls back to cards. */
export function resolveSavedViewMode(state: FoldersPageState): FoldersViewMode {
  if (state.viewMode === 'cards' || state.viewMode === 'icons' || state.viewMode === 'list') {
    return state.viewMode
  }
  return state.listMode === true ? 'list' : 'cards'
}

export function resolveSavedPresenceFilter(state: FoldersPageState): PresenceFilter {
  return state.presenceFilter === 'library' || state.presenceFilter === 'new' ? state.presenceFilter : 'all'
}

/** The folder to reopen: the last one, else the last library or file system location. */
export function resolveSavedPath(state: FoldersPageState): string | null {
  return state.path || state.libraryPath || state.filesystemPath || null
}
