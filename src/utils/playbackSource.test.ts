import {describe, expect, it} from 'vitest'
import {playbackSource} from './playbackSource'

const ID = '0f8fad5b-d9cb-469f-a165-70867728950e'

describe('playbackSource', () => {
  it('names the NAS connection the file is played from', () => {
    expect(playbackSource({path: `nas://${ID}/Movies/a.mp4`, sourceNames: ' Home NAS '}))
      .toEqual({kind: 'nas', icon: 'mdi-server-network', name: 'Home NAS'})
  })

  it('detects cloud providers from the path', () => {
    expect(playbackSource({path: `dropbox://${ID}/abc`, sourceNames: 'Work'})).toEqual({kind: 'dropbox', icon: 'mdi-dropbox', name: 'Work'})
    expect(playbackSource({path: `onedrive://${ID}/abc`})).toEqual({kind: 'onedrive', icon: 'mdi-microsoft-onedrive', name: null})
    expect(playbackSource({path: 'gdrive://1AbCdEfGhIjKlMnOpQrStUvWxYz012345'})?.kind).toBe('gdrive')
  })

  it('treats web links and plain paths without connection names', () => {
    expect(playbackSource({path: 'https://www.youtube.com/watch?v=dQw4w9WgXcQ', sourceNames: 'x'})).toEqual({kind: 'web', icon: 'mdi-web', name: null})
    expect(playbackSource({path: '/Users/me/a.mp4', sourceNames: 'x'})).toEqual({kind: 'local', icon: 'mdi-harddisk', name: null})
  })

  it('returns null without a media path', () => {
    expect(playbackSource(null)).toBeNull()
    expect(playbackSource({path: ''})).toBeNull()
  })
})
