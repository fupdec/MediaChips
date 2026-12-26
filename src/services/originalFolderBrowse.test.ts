import {beforeEach, describe, expect, it, vi} from 'vitest'
import type {NasConnection} from '@shared/nas'

const get = vi.hoisted(() => vi.fn())
vi.mock('./apiClient', () => ({apiClient: {get}}))

import {browseDriveFolder, browseLocalFolder, browseNasFolder} from './originalFolderBrowse'

const nas = (root: string) => ({id: 'nas-1', name: 'Home NAS', root}) as NasConnection

describe('folder browsing for original operations', () => {
  beforeEach(() => { get.mockReset() })

  it('starts from the default place unless the local folder is absolute', () => {
    expect(browseLocalFolder('/media').initialPath).toBe('/media')
    expect(browseLocalFolder('D:\\media').initialPath).toBe('D:\\media')
    expect(browseLocalFolder('media').initialPath).toBe('')
  })

  it('converts between NAS browser paths and destinations inside the root', () => {
    const browse = browseNasFolder(nas('/share/media'), '/films/new/')
    expect(browse.initialPath).toBe('/share/media/films/new')
    expect(browse.toDestination('/share/media/films')).toBe('films')
    expect(browse.toDestination('/share/media')).toBe('')
    expect(browse.titles['/share/media']).toBe('Home NAS')
    expect(browseNasFolder(nas('/'), 'films').initialPath).toBe('/films')
  })

  it('returns Drive folder IDs and describes them by name', async () => {
    get.mockResolvedValue({data: {files: [{id: 'folder_12345', name: 'Films', isFolder: true}]}})
    const browse = browseDriveFolder('root', 'Google Drive')
    const {entries} = await browse.loader!({path: browse.initialPath})
    expect(browse.toDestination(browse.initialPath)).toBe('root')
    expect(browse.describe!(browse.initialPath)).toBe('Google Drive')
    expect(browse.toDestination(entries[0].path)).toBe('folder_12345')
    expect(browse.describe!(entries[0].path)).toBe('Films')
  })
})
