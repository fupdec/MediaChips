import {beforeEach, describe, expect, it, vi} from 'vitest'
import {ref} from 'vue'

const {createFolder, createFile, renameEntry, setNotification} = vi.hoisted(() => ({
  createFolder: vi.fn(),
  createFile: vi.fn(),
  renameEntry: vi.fn(),
  setNotification: vi.fn(),
}))

vi.mock('@/services/typedApi', () => ({typedApi: {createFolder, createFile, renameEntry}}))
vi.mock('@/services/notificationService', () => ({setNotification}))

import {folderEntryNameProblem, joinFsPath, useFolderNameDialog} from './useFolderNameDialog'

const t = (key: string, params?: Record<string, string | number>) =>
  params?.name ? `${key}:${params.name}` : key

function setup(path: string | null = '/media/videos', remote = false) {
  const onCreated = vi.fn()
  const onRenamed = vi.fn()
  const dialog = useFolderNameDialog({t, currentPath: ref(path), isRemoteBrowse: ref(remote), onCreated, onRenamed})
  return {dialog, onCreated, onRenamed}
}

beforeEach(() => {
  vi.resetAllMocks()
  createFolder.mockResolvedValue({})
  createFile.mockResolvedValue({})
})

describe('folder entry names', () => {
  it('joins with the separator the parent uses', () => {
    expect(joinFsPath('/media', 'a')).toBe('/media/a')
    expect(joinFsPath('/', 'a')).toBe('/a')
    expect(joinFsPath('C:\\Videos', 'a')).toBe('C:\\Videos\\a')
    expect(joinFsPath('C:\\', 'a')).toBe('C:\\a')
  })

  it.each([['', 'empty'], ['.', 'invalid'], ['..', 'invalid'], ['a/b', 'invalid'], ['a\\b', 'invalid'], ['clip.mp4', null]])(
    'checks %j', (name, problem) => {
      expect(folderEntryNameProblem(name)).toBe(problem)
    },
  )
})

describe('useFolderNameDialog', () => {
  it('does not open create dialogs without a local folder', () => {
    const none = setup(null).dialog
    none.openCreateFolder()
    expect(none.open.value).toBe(false)
    const remote = setup('/x', true).dialog
    remote.openCreateFile()
    remote.openRename({path: '/x/a', name: 'a'})
    expect(remote.open.value).toBe(false)
  })

  it('creates a folder in the current path and reloads the listing', async () => {
    const {dialog, onCreated} = setup()
    dialog.openCreateFolder()
    expect(dialog.title.value).toBe('folders_browser.new_folder')
    dialog.name.value = '  Clips  '
    await dialog.submit()
    expect(createFolder).toHaveBeenCalledWith('/media/videos/Clips')
    expect(createFile).not.toHaveBeenCalled()
    expect(dialog.open.value).toBe(false)
    expect(dialog.name.value).toBe('')
    expect(setNotification).toHaveBeenCalledWith({type: 'success', title: 'folders_browser.new_folder_done:Clips'})
    expect(onCreated).toHaveBeenCalledTimes(1)
  })

  it('creates a file in file mode', async () => {
    const {dialog} = setup()
    dialog.openCreateFile()
    expect(dialog.icon.value).toBe('file-plus-outline')
    dialog.name.value = 'notes.txt'
    await dialog.submit()
    expect(createFile).toHaveBeenCalledWith('/media/videos/notes.txt')
  })

  it('rejects names with separators without calling the API', async () => {
    const {dialog} = setup()
    dialog.openCreateFolder()
    dialog.name.value = '../up'
    await dialog.submit()
    expect(dialog.error.value).toBe('folders_browser.new_folder_invalid')
    expect(dialog.open.value).toBe(true)
    expect(createFolder).not.toHaveBeenCalled()
  })

  it('shows the server message and keeps the dialog open on failure', async () => {
    createFolder.mockRejectedValue({response: {data: {message: 'Already exists'}}})
    const {dialog, onCreated} = setup()
    dialog.openCreateFolder()
    dialog.name.value = 'Clips'
    await dialog.submit()
    expect(dialog.error.value).toBe('Already exists')
    expect(dialog.open.value).toBe(true)
    expect(dialog.busy.value).toBe(false)
    expect(onCreated).not.toHaveBeenCalled()
  })

  it('renames an entry and reports the new path', async () => {
    renameEntry.mockResolvedValue({data: {renamed: '/media/videos/new.mp4'}})
    const {dialog, onRenamed} = setup()
    const target = {path: '/media/videos/old.mp4', name: 'old.mp4'}
    dialog.openRename(target)
    expect(dialog.name.value).toBe('old.mp4')
    expect(dialog.mode.value).toBe('rename')
    dialog.name.value = 'new.mp4'
    await dialog.submit()
    expect(renameEntry).toHaveBeenCalledWith('/media/videos/old.mp4', 'new.mp4')
    expect(dialog.open.value).toBe(false)
    expect(onRenamed).toHaveBeenCalledWith(target, '/media/videos/new.mp4')
  })

  it('closes without a request when the name is unchanged', async () => {
    const {dialog, onRenamed} = setup()
    dialog.openRename({path: '/media/videos/a', name: 'a'})
    await dialog.submit()
    expect(renameEntry).not.toHaveBeenCalled()
    expect(onRenamed).not.toHaveBeenCalled()
    expect(dialog.open.value).toBe(false)
  })
})
