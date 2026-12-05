import {describe, expect, it} from 'vitest'
import {resolveFoldersHotkey, resolveFoldersPageKey} from './foldersHotkeys'

describe('resolveFoldersHotkey', () => {
  it('uses Backspace to go up, not delete', () => {
    expect(resolveFoldersHotkey({code: 'Backspace', focusedKind: 'media'})).toBe('go-up')
    expect(resolveFoldersHotkey({code: 'Backspace', focusedKind: 'folder'})).toBe('go-up')
    expect(resolveFoldersHotkey({
      code: 'Backspace',
      metaKey: true,
      focusedKind: 'media',
    })).toBe('delete-media')
  })

  it('deletes media with Delete', () => {
    expect(resolveFoldersHotkey({code: 'Delete', focusedKind: 'media'})).toBe('delete-media')
    expect(resolveFoldersHotkey({code: 'Delete', focusedKind: 'folder'})).toBe(null)
  })

  it('opens folder on Enter and tags on T', () => {
    expect(resolveFoldersHotkey({code: 'Enter', focusedKind: 'folder'})).toBe('open-folder')
    expect(resolveFoldersHotkey({code: 'Enter', focusedKind: 'media'})).toBe('edit-media')
    expect(resolveFoldersHotkey({code: 'Enter', focusedKind: 'pending'})).toBe('edit-media')
    expect(resolveFoldersHotkey({code: 'KeyT', focusedKind: 'folder'})).toBe('open-tags')
  })

  it('plays pending files with Space', () => {
    expect(resolveFoldersHotkey({code: 'Space', focusedKind: 'pending'})).toBe('play-media')
  })

  it('maps history and alt-up', () => {
    expect(resolveFoldersHotkey({
      code: 'BracketLeft',
      metaKey: true,
      focusedKind: null,
    })).toBe('history-back')
    expect(resolveFoldersHotkey({
      code: 'ArrowUp',
      altKey: true,
      focusedKind: null,
    })).toBe('go-up')
  })
})

describe('resolveFoldersPageKey', () => {
  const base = {canCreate: true, canEditEntries: true, focusedKind: null, hasSelection: false} as const

  it('creates folders and files with Mod+Shift+N and Mod+Alt+N in a local folder', () => {
    expect(resolveFoldersPageKey({...base, code: 'KeyN', metaKey: true, shiftKey: true})).toBe('new-folder')
    expect(resolveFoldersPageKey({...base, code: 'KeyN', ctrlKey: true, altKey: true})).toBe('new-file')
    expect(resolveFoldersPageKey({...base, code: 'KeyN', metaKey: true, shiftKey: true, altKey: true})).toBeNull()
    expect(resolveFoldersPageKey({...base, code: 'KeyN', metaKey: true})).toBeNull()
    expect(resolveFoldersPageKey({...base, canCreate: false, code: 'KeyN', metaKey: true, shiftKey: true})).toBeNull()
  })

  it('creates entries even in selection mode, but edits nothing there', () => {
    const selecting = {...base, canEditEntries: false, focusedKind: 'folder' as const, hasSelection: true}
    expect(resolveFoldersPageKey({...selecting, code: 'KeyN', metaKey: true, shiftKey: true})).toBe('new-folder')
    expect(resolveFoldersPageKey({...selecting, code: 'F2'})).toBeNull()
    expect(resolveFoldersPageKey({...selecting, code: 'Delete'})).toBeNull()
  })

  it('renames the focused entry with F2', () => {
    expect(resolveFoldersPageKey({...base, code: 'F2', focusedKind: 'media'})).toBe('rename')
    expect(resolveFoldersPageKey({...base, code: 'F2'})).toBeNull()
    expect(resolveFoldersPageKey({...base, code: 'F2', focusedKind: 'folder', metaKey: true})).toBeNull()
  })

  it('deletes the selection first, then the focused folder or new file', () => {
    expect(resolveFoldersPageKey({...base, code: 'Delete', focusedKind: 'folder', hasSelection: true})).toBe('delete-selected')
    expect(resolveFoldersPageKey({...base, code: 'Delete', focusedKind: 'folder'})).toBe('delete-folder')
    expect(resolveFoldersPageKey({...base, code: 'Backspace', metaKey: true, focusedKind: 'pending'})).toBe('delete-pending')
    expect(resolveFoldersPageKey({...base, code: 'Backspace', focusedKind: 'folder'})).toBeNull()
    expect(resolveFoldersPageKey({...base, code: 'Delete', shiftKey: true, focusedKind: 'folder'})).toBeNull()
  })

  it('leaves Delete on a media card to the library delete flow', () => {
    expect(resolveFoldersPageKey({...base, code: 'Delete', focusedKind: 'media'})).toBeNull()
  })
})
