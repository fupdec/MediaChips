import {describe, expect, it, vi} from 'vitest'
import type {ContextMenuEntry} from '@/types/stores'
import {
  buildFolderContextMenu,
  buildFsFileContextMenu,
  folderNameFromPath,
  type FoldersMenuActions,
} from './foldersContextMenus'

const t = (key: string) => key

function actions(): FoldersMenuActions {
  return {
    openFolder: vi.fn(),
    playAll: vi.fn(),
    copyName: vi.fn(),
    copyPath: vi.fn(),
    editFolderTags: vi.fn(),
    reveal: vi.fn(),
    rename: vi.fn(),
    copyTo: vi.fn(),
    moveTo: vi.fn(),
    deleteFolder: vi.fn(),
    deleteSelected: vi.fn(),
    copySelectedNames: vi.fn(),
    addSelectedToLibrary: vi.fn(),
    toggleFolderSelect: vi.fn(),
    pendingFile: vi.fn(),
  }
}

const names = (menu: ContextMenuEntry[]) => menu.map((entry) => entry.type === 'divider' ? '---' : entry.name)
function run(menu: ContextMenuEntry[], name: string) {
  const entry = menu.find((candidate) => candidate.name === name)
  if (!entry?.action) throw new Error(`No entry ${name}`)
  entry.action()
}

describe('folderNameFromPath', () => {
  it.each([
    ['/media/videos', 'videos'],
    ['/media/videos/', 'videos'],
    ['C:\\Users\\me\\Clips', 'Clips'],
    ['/', '/'],
  ])('%s -> %s', (path, name) => {
    expect(folderNameFromPath(path)).toBe(name)
  })
})

describe('buildFolderContextMenu', () => {
  it('acts on the folder alone when it is not part of a multi-selection', () => {
    const handlers = actions()
    const menu = buildFolderContextMenu(t, {path: '/media/Clips', selected: false, selectionActive: false}, handlers)
    expect(names(menu)).toEqual([
      'folders_browser.open_folder', 'folders_browser.play_all', '---',
      'folders_browser.copy_names', 'context_menu.copy_path', '---',
      'media.adding.folder_tags_edit', 'folders_browser.reveal', 'folders_browser.rename_entry', '---',
      'folders_browser.copy_selected', 'folders_browser.move_selected', '---',
      'appbar.buttons.select', '---',
      'folders_browser.delete_folder',
    ])
    run(menu, 'folders_browser.copy_names')
    expect(handlers.copyName).toHaveBeenCalledWith('Clips')
    run(menu, 'folders_browser.rename_entry')
    expect(handlers.rename).toHaveBeenCalledWith({path: '/media/Clips', name: 'Clips'})
    run(menu, 'folders_browser.move_selected')
    expect(handlers.moveTo).toHaveBeenCalledWith([{path: '/media/Clips', name: 'Clips'}])
    run(menu, 'folders_browser.delete_folder')
    expect(handlers.deleteFolder).toHaveBeenCalledWith('/media/Clips')
    expect(menu.at(-1)).toMatchObject({color: 'error'})
  })

  it('acts on the selection when the folder is one of several selected entries', () => {
    const handlers = actions()
    const menu = buildFolderContextMenu(t, {path: '/media/Clips', selected: true, selectionActive: true}, handlers)
    expect(names(menu)).toEqual([
      'folders_browser.copy_names', '---',
      'folders_browser.add_selected', 'folders_browser.copy_selected', 'folders_browser.move_selected', '---',
      'appbar.buttons.unselect', '---',
      'folders_browser.delete_selected',
    ])
    run(menu, 'folders_browser.copy_selected')
    expect(handlers.copyTo).toHaveBeenCalledWith()
    run(menu, 'appbar.buttons.unselect')
    expect(handlers.toggleFolderSelect).toHaveBeenCalledTimes(1)
    run(menu, 'folders_browser.delete_selected')
    expect(handlers.deleteSelected).toHaveBeenCalledTimes(1)
    expect(handlers.deleteFolder).not.toHaveBeenCalled()
  })
})

describe('buildFsFileContextMenu', () => {
  it('offers add, edit and play for a single file', () => {
    const handlers = actions()
    const menu = buildFsFileContextMenu(t, {path: '/media/new.mp4', name: 'new.mp4', selectionCount: 1}, handlers)
    expect(names(menu).slice(0, 3)).toEqual([
      'folders_browser.add_to_library', 'common.editing', 'media.preview.open_without_import',
    ])
    run(menu, 'common.editing')
    expect(handlers.pendingFile).toHaveBeenCalledWith('/media/new.mp4', 'edit')
    run(menu, 'context_menu.copy_path')
    expect(handlers.copyPath).toHaveBeenCalledWith('/media/new.mp4')
    run(menu, 'folders_browser.rename_entry')
    expect(handlers.rename).toHaveBeenCalledWith({path: '/media/new.mp4', name: 'new.mp4'})
    expect(names(menu).at(-1)).toBe('folders_browser.delete_selected')
  })

  it('switches to selection actions with several files selected', () => {
    const handlers = actions()
    const menu = buildFsFileContextMenu(t, {path: '/media/a.mp4', name: 'a.mp4', selectionCount: 3}, handlers)
    expect(names(menu)).toEqual([
      'folders_browser.add_selected', 'folders_browser.copy_names', '---',
      'folders_browser.copy_selected', 'folders_browser.move_selected', '---',
      'folders_browser.delete_selected',
    ])
    run(menu, 'folders_browser.copy_names')
    expect(handlers.copySelectedNames).toHaveBeenCalledTimes(1)
    expect(handlers.copyName).not.toHaveBeenCalled()
  })
})
