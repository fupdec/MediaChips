import {describe, expect, it, vi} from 'vitest'
import {
  isFullyTransparentColor,
  lockPlayerWindowBackground,
  markPlayerWindowClear,
  PLAYER_WINDOW_BACKGROUND,
  PLAYER_WINDOW_CLEAR,
} from './playerWindowBackground'

vi.mock('./playerFrame', () => ({
  getPlayerFrame: vi.fn(() => null),
}))

import {getPlayerFrame} from './playerFrame'

describe('isFullyTransparentColor', () => {
  it('detects Electron transparent fills', () => {
    expect(isFullyTransparentColor('#00000000')).toBe(true)
    expect(isFullyTransparentColor('#00ffffff')).toBe(true)
    expect(isFullyTransparentColor('rgba(0, 0, 0, 0)')).toBe(true)
    expect(isFullyTransparentColor('#000000')).toBe(false)
    expect(isFullyTransparentColor('#ffffffff')).toBe(false)
    expect(isFullyTransparentColor('rgba(0, 0, 0, 1)')).toBe(false)
  })
})

describe('lockPlayerWindowBackground', () => {
  it('forces an opaque HTML5 player window back to black', () => {
    const overlay = {
      isDestroyed: () => false,
      getBackgroundColor: () => '#ffffff',
      setBackgroundColor: vi.fn(),
    }
    lockPlayerWindowBackground(overlay)
    expect(overlay.setBackgroundColor).toHaveBeenCalledWith(PLAYER_WINDOW_BACKGROUND)
  })

  it('forces a clear native-video overlay back to transparent', () => {
    const overlay = {
      isDestroyed: () => false,
      getBackgroundColor: () => '#00000000',
      setBackgroundColor: vi.fn(),
    }
    lockPlayerWindowBackground(overlay)
    expect(overlay.setBackgroundColor).toHaveBeenCalledWith(PLAYER_WINDOW_CLEAR)
  })

  it('restores clear fill after light theme bleaches a marked native window', () => {
    const overlay = {
      isDestroyed: () => false,
      getBackgroundColor: () => '#ffffff',
      setBackgroundColor: vi.fn(),
    }
    markPlayerWindowClear(overlay)
    lockPlayerWindowBackground(overlay)
    expect(overlay.setBackgroundColor).toHaveBeenCalledWith(PLAYER_WINDOW_CLEAR)
  })

  it('keeps the Windows frame black and the overlay clear', () => {
    const frameWindow = {
      isDestroyed: () => false,
      setBackgroundColor: vi.fn(),
    }
    vi.mocked(getPlayerFrame).mockReturnValue({
      window: frameWindow as never,
      allowClose: false,
    })
    const overlay = {
      isDestroyed: () => false,
      getBackgroundColor: () => '#ffffff',
      setBackgroundColor: vi.fn(),
    }
    lockPlayerWindowBackground(overlay)
    expect(frameWindow.setBackgroundColor).toHaveBeenCalledWith(PLAYER_WINDOW_BACKGROUND)
    expect(overlay.setBackgroundColor).toHaveBeenCalledWith(PLAYER_WINDOW_CLEAR)
  })
})
