import {describe, expect, it} from 'vitest'
import type {MediaCopy} from '@shared/mediaCopies'
import {canSaveOffline, isLocalFile, mediaFileActions, needsRelink} from './mediaFileActions'

const copy = (patch: Partial<MediaCopy> = {}): MediaCopy => ({id: 'a', path: '/videos/a.mp4', provider: 'local',
  availability: 'available', verifiedAt: null, verified: false, primary: true, ...patch})
const nas = {provider: 'nas' as const, path: 'nas://11111111-1111-4111-8111-111111111111/a.mp4'}

describe('actions of a media file', () => {
  it('offers offline storage only on the main remote file', () => {
    expect(canSaveOffline(copy())).toBe(false)
    expect(canSaveOffline(copy(nas))).toBe(true)
    expect(canSaveOffline(copy({provider: 'dropbox'}))).toBe(true)
    expect(canSaveOffline(copy({...nas, primary: false}))).toBe(false)
  })

  it('changes the path of the main local file in one step', () => {
    expect(mediaFileActions(copy(), false)).toEqual(['editPath', 'relink', 'download', 'transfer', 'delete'])
  })

  it('renames and moves other files through file operations and never relinks them', () => {
    expect(mediaFileActions(copy({primary: false, verified: true}), true)).toEqual(['rename', 'move', 'download', 'transfer', 'detach', 'delete'])
    expect(mediaFileActions(copy(nas), false)).toEqual(['rename', 'move', 'relink', 'download', 'transfer', 'delete'])
  })

  it('offers relinking of a missing main file in the row instead of the menu', () => {
    const missing = copy({availability: 'unavailable'})
    expect(needsRelink(missing)).toBe(true)
    expect(mediaFileActions(missing, false)).toEqual(['download', 'transfer', 'delete'])
    expect(needsRelink(copy({availability: 'unavailable', primary: false}))).toBe(false)
    expect(needsRelink(copy({...nas, availability: 'unavailable'}))).toBe(false)
  })

  it('has no file actions for web videos', () => {
    const web = copy({path: 'https://xhamster.com/videos/xhAb12'})
    expect(isLocalFile(web)).toBe(false)
    expect(mediaFileActions(web, false)).toEqual([])
  })
})
