import {describe, expect, it} from 'vitest'
import {playbackSource} from './playbackSource'

const ID = '0f8fad5b-d9cb-469f-a165-70867728950e'

describe('playbackSource', () => {
  it('names the NAS connection the card path points to', () => {
    expect(playbackSource({path: `nas://${ID}/Movies/a.mp4`, pathSourceName: ' Home NAS '}))
      .toEqual({kind: 'nas', icon: 'mdi-server-network', name: 'Home NAS', offline: false})
  })

  it('detects cloud providers from the path', () => {
    expect(playbackSource({path: `dropbox://${ID}/abc`, pathSourceName: 'Work'})).toEqual({kind: 'dropbox', icon: 'mdi-dropbox', name: 'Work', offline: false})
    expect(playbackSource({path: `onedrive://${ID}/abc`})).toEqual({kind: 'onedrive', icon: 'mdi-microsoft-onedrive', name: null, offline: false})
    expect(playbackSource({path: 'gdrive://1AbCdEfGhIjKlMnOpQrStUvWxYz012345'})?.kind).toBe('gdrive')
  })

  it('treats web links and plain paths without connection names', () => {
    expect(playbackSource({path: 'https://www.youtube.com/watch?v=dQw4w9WgXcQ', pathSourceName: 'x'})).toEqual({kind: 'web', icon: 'mdi-web', name: null, offline: false})
    expect(playbackSource({path: '/Users/me/a.mp4', pathSourceName: 'x'})).toEqual({kind: 'local', icon: 'mdi-harddisk', name: null, offline: false})
  })

  it('prefers the source the server actually streams from over the card path', () => {
    const media = {path: `nas://${ID}/Movies/a.mp4`, pathSourceName: 'Home NAS'}
    expect(playbackSource(media, {provider: 'local', name: null, offline: false}))
      .toEqual({kind: 'local', icon: 'mdi-harddisk', name: null, offline: false})
    expect(playbackSource(media, {provider: 'nas', name: 'Backup NAS', offline: false})?.name).toBe('Backup NAS')
    expect(playbackSource(media, {provider: 'nas', name: 'Home NAS', offline: true}))
      .toEqual({kind: 'nas', icon: 'mdi-download-circle-outline', name: 'Home NAS', offline: true})
  })

  it('names nothing for a card with copies until the server reports the played copy', () => {
    const media = {path: `nas://${ID}/Movies/a.mp4`, pathSourceName: 'Home NAS', hasCopies: 1}
    expect(playbackSource(media)).toBeNull()
    expect(playbackSource(media, {provider: 'local', name: null, offline: false})?.kind).toBe('local')
  })

  it('returns null without a media path', () => {
    expect(playbackSource(null)).toBeNull()
    expect(playbackSource({path: ''})).toBeNull()
  })
})
