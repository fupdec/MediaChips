import {beforeEach, describe, expect, it} from 'vitest'
import {
  FOLDERS_PAGE_STORAGE_KEY,
  readFoldersPageState,
  resolveSavedPath,
  resolveSavedPresenceFilter,
  resolveSavedViewMode,
  writeFoldersPageState,
} from './foldersPageState'

beforeEach(() => {
  window.localStorage.clear()
})

describe('folders page state storage', () => {
  it('merges patches into the stored state', () => {
    writeFoldersPageState({viewMode: 'icons'})
    writeFoldersPageState({path: '/videos'})
    expect(readFoldersPageState()).toEqual({viewMode: 'icons', path: '/videos'})
  })

  it.each(['not json', 'null', '42', '[1,2]'])('ignores a damaged value %s', (raw) => {
    window.localStorage.setItem(FOLDERS_PAGE_STORAGE_KEY, raw)
    expect(readFoldersPageState()).toEqual({})
    writeFoldersPageState({showFiltersPanel: true})
    expect(readFoldersPageState()).toEqual({showFiltersPanel: true})
  })
})

describe('restoring saved folders page settings', () => {
  it('prefers viewMode and falls back to the legacy listMode flag', () => {
    expect(resolveSavedViewMode({viewMode: 'icons', listMode: true})).toBe('icons')
    expect(resolveSavedViewMode({listMode: true})).toBe('list')
    expect(resolveSavedViewMode({viewMode: 'grid' as never})).toBe('cards')
    expect(resolveSavedViewMode({})).toBe('cards')
  })

  it('accepts only known presence filters', () => {
    expect(resolveSavedPresenceFilter({presenceFilter: 'new'})).toBe('new')
    expect(resolveSavedPresenceFilter({presenceFilter: 'library'})).toBe('library')
    expect(resolveSavedPresenceFilter({presenceFilter: 'other' as never})).toBe('all')
  })

  it('reopens the last folder, then the last library or file system location', () => {
    expect(resolveSavedPath({path: '/a', libraryPath: '/b', filesystemPath: '/c'})).toBe('/a')
    expect(resolveSavedPath({path: null, libraryPath: '/b', filesystemPath: '/c'})).toBe('/b')
    expect(resolveSavedPath({filesystemPath: '/c'})).toBe('/c')
    expect(resolveSavedPath({path: ''})).toBeNull()
  })
})
