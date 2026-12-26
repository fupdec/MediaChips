import {describe, expect, it} from 'vitest'
import {
  createPlayerOpeningPosterGate,
  readPlayerOpeningSrc,
  resolvePlayerOpeningPosterUrl,
} from './playerOpeningPoster'

describe('resolvePlayerOpeningPosterUrl', () => {
  it('prefers the playlist thumb of the file being opened', () => {
    expect(resolvePlayerOpeningPosterUrl({
      audio: false,
      playlistThumb: '/thumbs/22.jpg',
      mediaId: 11,
      resolveThumb: (id) => `/thumbs/${id}.jpg`,
    })).toBe('/thumbs/22.jpg')
  })

  it('falls back to the opening media id when the playlist thumb is missing', () => {
    expect(resolvePlayerOpeningPosterUrl({
      audio: false,
      playlistThumb: '/images/unavailable.png',
      mediaId: 22,
      resolveThumb: (id) => `/thumbs/${id}.jpg`,
    })).toBe('/thumbs/22.jpg')
  })

  it('does not use a previous video id once the opening item is known', () => {
    expect(resolvePlayerOpeningPosterUrl({
      audio: false,
      playlistThumb: '',
      mediaId: 22,
      resolveThumb: (id) => `/thumbs/${id}.jpg`,
    })).toBe('/thumbs/22.jpg')
  })

  it('skips audio and items without a thumb', () => {
    expect(resolvePlayerOpeningPosterUrl({
      audio: true,
      playlistThumb: '/thumbs/22.jpg',
      mediaId: 22,
    })).toBeUndefined()
    expect(resolvePlayerOpeningPosterUrl({
      audio: false,
      playlistThumb: '/images/unavailable.png',
      mediaId: 0,
    })).toBeUndefined()
  })
})

describe('readPlayerOpeningSrc', () => {
  it('reads the HTML src attribute so a cleared element is empty', () => {
    expect(readPlayerOpeningSrc({
      src: 'http://local/page',
      getAttribute: () => null,
    })).toBe('')
    expect(readPlayerOpeningSrc({
      src: 'http://local/page',
      getAttribute: () => '/api/video/2',
    })).toBe('/api/video/2')
  })

  it('reads mpv from the element src property', () => {
    expect(readPlayerOpeningSrc({
      isMpv: true,
      src: '/videos/clip.mkv',
      getAttribute: () => null,
    })).toBe('/videos/clip.mkv')
  })
})

describe('createPlayerOpeningPosterGate', () => {
  it('ignores frames from the previous src until the new source is attached', () => {
    const gate = createPlayerOpeningPosterGate()
    gate.begin('http://local/old.mp4')

    expect(gate.canReveal({
      src: 'http://local/old.mp4',
      readyState: 4,
      seeking: false,
      webVideoLoading: false,
      playbackError: false,
    })).toBe(false)

    gate.noteSrc('')
    expect(gate.canReveal({
      src: '',
      readyState: 0,
      seeking: false,
      webVideoLoading: true,
      playbackError: false,
    })).toBe(false)

    gate.noteSrc('http://local/new-stream')
    expect(gate.canReveal({
      src: 'http://local/new-stream',
      readyState: 1,
      seeking: false,
      webVideoLoading: true,
      playbackError: false,
    })).toBe(false)

    expect(gate.canReveal({
      src: 'http://local/new-stream',
      readyState: 2,
      seeking: false,
      webVideoLoading: false,
      playbackError: false,
    })).toBe(true)
  })

  it('keeps the poster up while a stream is still preparing', () => {
    const gate = createPlayerOpeningPosterGate()
    gate.begin('http://local/old.mp4')
    gate.noteSrc('')
    gate.noteSrc('http://local/slow-stream')

    expect(gate.canReveal({
      src: 'http://local/slow-stream',
      readyState: 4,
      seeking: false,
      webVideoLoading: true,
      playbackError: false,
    })).toBe(false)
  })

  it('reveals on error so the failure UI is not covered', () => {
    const gate = createPlayerOpeningPosterGate()
    gate.begin('http://local/old.mp4')
    expect(gate.canReveal({
      src: 'http://local/old.mp4',
      readyState: 4,
      seeking: false,
      webVideoLoading: false,
      playbackError: true,
    })).toBe(true)
  })
})
