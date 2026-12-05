import type {ContextMenuEntry} from '@/types/stores'

type Translate = (key: string, params?: Record<string, string | number>) => string
export type FolderMenuEntry = {path: string; name: string}

/** What the Folders page does for its context menus; the menus only decide which entries to show. */
export type FoldersMenuActions = {
  openFolder: (path: string) => void
  playAll: (path: string) => void
  copyName: (name: string) => void
  copyPath: (path: string) => void
  editFolderTags: (path: string) => void
  reveal: (path: string) => void
  rename: (target: FolderMenuEntry) => void
  /** Without entries: the current selection. */
  copyTo: (entries?: FolderMenuEntry[]) => void
  moveTo: (entries?: FolderMenuEntry[]) => void
  deleteFolder: (path: string) => void
  deleteSelected: () => void
  copySelectedNames: () => void
  addSelectedToLibrary: () => void
  toggleFolderSelect: () => void
  pendingFile: (path: string, action: 'add' | 'edit' | 'play') => void
}

const divider: ContextMenuEntry = {type: 'divider'}

function item(name: string, icon: string, action: () => void, color?: string): ContextMenuEntry {
  return color ? {name, type: 'item', icon, color, action} : {name, type: 'item', icon, action}
}

export function folderNameFromPath(folderPath: string): string {
  return folderPath.split(/[/\\]/).filter(Boolean).pop() || folderPath
}

/**
 * A folder tile's menu. With several entries selected and this folder among them, it acts on the selection;
 * otherwise on this folder alone.
 */
export function buildFolderContextMenu(
  t: Translate,
  folder: {path: string; selected: boolean; selectionActive: boolean},
  actions: FoldersMenuActions,
): ContextMenuEntry[] {
  const select = folder.selected
    ? item(t('appbar.buttons.unselect'), 'checkbox-blank-outline', actions.toggleFolderSelect)
    : item(t('appbar.buttons.select'), 'checkbox-marked-outline', actions.toggleFolderSelect)

  if (folder.selectionActive) {
    return [
      item(t('folders_browser.copy_names'), 'content-copy', actions.copySelectedNames),
      divider,
      item(t('folders_browser.add_selected'), 'plus', actions.addSelectedToLibrary),
      item(t('folders_browser.copy_selected'), 'content-copy', () => actions.copyTo()),
      item(t('folders_browser.move_selected'), 'file-move-outline', () => actions.moveTo()),
      divider,
      select,
      divider,
      item(t('folders_browser.delete_selected'), 'delete', actions.deleteSelected, 'error'),
    ]
  }

  const name = folderNameFromPath(folder.path)
  const entries = [{path: folder.path, name}]
  return [
    item(t('folders_browser.open_folder'), 'folder-open', () => actions.openFolder(folder.path)),
    item(t('folders_browser.play_all'), 'play', () => actions.playAll(folder.path)),
    divider,
    item(t('folders_browser.copy_names'), 'content-copy', () => actions.copyName(name)),
    item(t('context_menu.copy_path'), 'content-copy', () => actions.copyPath(folder.path)),
    divider,
    item(t('media.adding.folder_tags_edit'), 'tag-multiple-outline', () => actions.editFolderTags(folder.path)),
    item(t('folders_browser.reveal'), 'folder-outline', () => actions.reveal(folder.path)),
    item(t('folders_browser.rename_entry'), 'pencil-outline', () => actions.rename({path: folder.path, name})),
    divider,
    item(t('folders_browser.copy_selected'), 'content-copy', () => actions.copyTo(entries)),
    item(t('folders_browser.move_selected'), 'file-move-outline', () => actions.moveTo(entries)),
    divider,
    select,
    divider,
    item(t('folders_browser.delete_folder'), 'delete', () => actions.deleteFolder(folder.path), 'error'),
  ]
}

/**
 * The menu of a file that is not in the library yet. The page selects the file before opening it, so copy, move
 * and delete act on the selection either way.
 */
export function buildFsFileContextMenu(
  t: Translate,
  file: {path: string; name: string; selectionCount: number},
  actions: FoldersMenuActions,
): ContextMenuEntry[] {
  const selectionTail = [
    item(t('folders_browser.copy_selected'), 'content-copy', () => actions.copyTo()),
    item(t('folders_browser.move_selected'), 'file-move-outline', () => actions.moveTo()),
    divider,
    item(t('folders_browser.delete_selected'), 'delete', actions.deleteSelected, 'error'),
  ]

  if (file.selectionCount > 1) {
    return [
      item(t('folders_browser.add_selected'), 'plus', actions.addSelectedToLibrary),
      item(t('folders_browser.copy_names'), 'content-copy', actions.copySelectedNames),
      divider,
      ...selectionTail,
    ]
  }

  return [
    item(t('folders_browser.add_to_library'), 'plus', () => actions.pendingFile(file.path, 'add')),
    item(t('common.editing'), 'pencil', () => actions.pendingFile(file.path, 'edit')),
    item(t('media.preview.open_without_import'), 'play', () => actions.pendingFile(file.path, 'play')),
    divider,
    item(t('context_menu.copy_path'), 'content-copy', () => actions.copyPath(file.path)),
    item(t('folders_browser.copy_names'), 'content-copy', () => actions.copyName(file.name)),
    item(t('folders_browser.rename_entry'), 'pencil-outline', () => actions.rename({path: file.path, name: file.name})),
    divider,
    ...selectionTail,
  ]
}
