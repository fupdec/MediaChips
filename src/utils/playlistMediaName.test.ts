import {describe, expect, it} from 'vitest'
import {playlistMediaName} from './playlistMediaName'

describe('playlistMediaName', () => {
  it('reads the media relation returned by the playlist API', () => {
    expect(playlistMediaName({mediaId: 1, playlistId: 2, media: {name: 'Video title'}})).toBe('Video title')
  })

  it('falls back to the media ID for missing names', () => {
    expect(playlistMediaName({mediaId: 1, playlistId: 2, media: null})).toBe('1')
    expect(playlistMediaName({mediaId: 1, playlistId: 2, media: {name: '  '}})).toBe('1')
  })
})
