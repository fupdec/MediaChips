import {describe, expect, it} from 'vitest'
import {playlistCollageFit} from './playlistCollageFit'

describe('playlistCollageFit', () => {
  it('crops landscape and near-16:9 thumbs to fill the cell', () => {
    expect(playlistCollageFit(16 / 9)).toBe('cover')
    expect(playlistCollageFit(4 / 3)).toBe('cover')
    expect(playlistCollageFit(1)).toBe('cover')
    expect(playlistCollageFit(21 / 9)).toBe('cover')
  })

  it('letterboxes portrait thumbs so faces are not crushed', () => {
    expect(playlistCollageFit(9 / 16)).toBe('contain')
    expect(playlistCollageFit(0.75)).toBe('contain')
    expect(playlistCollageFit(0.94)).toBe('contain')
  })

  it('falls back to cover for invalid ratios', () => {
    expect(playlistCollageFit(0)).toBe('cover')
    expect(playlistCollageFit(-1)).toBe('cover')
    expect(playlistCollageFit(Number.NaN)).toBe('cover')
  })
})
