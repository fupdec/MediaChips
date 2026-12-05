export type FoldersHotkeyAction =
  | 'go-up'
  | 'history-back'
  | 'history-forward'
  | 'open-folder'
  | 'open-tags'
  | 'delete-media'
  | 'play-media'
  | 'edit-media'
  | null

export type FoldersFocusKind = 'folder' | 'media' | 'pending' | null

export function resolveFoldersHotkey(input: {
  code: string
  metaKey?: boolean
  ctrlKey?: boolean
  altKey?: boolean
  shiftKey?: boolean
  focusedKind: FoldersFocusKind
}): FoldersHotkeyAction {
  const meta = Boolean(input.metaKey || input.ctrlKey)
  const alt = Boolean(input.altKey)
  const shift = Boolean(input.shiftKey)

  if (shift) return null

  if (meta && !alt && input.code === 'BracketLeft') return 'history-back'
  if (meta && !alt && input.code === 'BracketRight') return 'history-forward'

  if (alt && input.code === 'ArrowUp') return 'go-up'

  if (input.code === 'Backspace') {
    if (meta && input.focusedKind === 'media') return 'delete-media'
    return 'go-up'
  }

  if (input.code === 'Delete' && input.focusedKind === 'media') return 'delete-media'

  if (meta || alt) return null

  if (input.code === 'KeyT') return 'open-tags'

  if (input.code === 'Enter' || input.code === 'KeyE') {
    if (input.focusedKind === 'folder') return 'open-folder'
    if (input.focusedKind === 'media' || input.focusedKind === 'pending') return 'edit-media'
    return null
  }

  if (input.code === 'Space' && (input.focusedKind === 'media' || input.focusedKind === 'pending')) {
    return 'play-media'
  }

  return null
}

export type FoldersPageKeyAction =
  | 'new-folder'
  | 'new-file'
  | 'rename'
  | 'delete-selected'
  | 'delete-folder'
  | 'delete-pending'
  | null

/**
 * File-manager shortcuts of the Folders page (create, rename, delete). Media cards keep the library's own delete
 * flow, so Delete on a focused media card is left to the app-wide hotkeys.
 */
export function resolveFoldersPageKey(input: {
  code: string
  metaKey?: boolean
  ctrlKey?: boolean
  altKey?: boolean
  shiftKey?: boolean
  /** A local folder is open, so entries can be created in it. */
  canCreate: boolean
  /** Not in selection mode and not browsing a remote source. */
  canEditEntries: boolean
  focusedKind: FoldersFocusKind
  hasSelection: boolean
}): FoldersPageKeyAction {
  const mod = Boolean(input.metaKey || input.ctrlKey)
  const alt = Boolean(input.altKey)
  const shift = Boolean(input.shiftKey)

  if (mod && input.code === 'KeyN' && shift !== alt) {
    if (!input.canCreate) return null
    return shift ? 'new-folder' : 'new-file'
  }
  if (!input.canEditEntries) return null

  if (input.code === 'F2' && !mod && !alt && input.focusedKind) return 'rename'

  if (!alt && !shift && (input.code === 'Delete' || (mod && input.code === 'Backspace'))) {
    if (input.hasSelection) return 'delete-selected'
    if (input.focusedKind === 'folder') return 'delete-folder'
    if (input.focusedKind === 'pending') return 'delete-pending'
  }
  return null
}
