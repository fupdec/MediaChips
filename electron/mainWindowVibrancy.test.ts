import {describe, it, expect, vi} from 'vitest'
import {applyMainWindowVibrancy, type VibrancyWindow} from './mainWindowVibrancy'

function fakeWindow(background = '#333333') {
  let color = background
  const win = {
    isDestroyed: vi.fn(() => false),
    setVibrancy: vi.fn(),
    getBackgroundColor: vi.fn(() => color),
    setBackgroundColor: vi.fn((next: string) => { color = next }),
  } satisfies VibrancyWindow
  return {win, color: () => color}
}

describe('applyMainWindowVibrancy', () => {
  it('turns on the sidebar material with a clear background on macOS', () => {
    const {win, color} = fakeWindow()
    expect(applyMainWindowVibrancy(win, true, 'darwin')).toBe(true)
    expect(win.setVibrancy).toHaveBeenCalledWith('sidebar')
    expect(color()).toBe('#00000000')
  })

  it('restores the original background when turned off', () => {
    const {win, color} = fakeWindow('#333333')
    applyMainWindowVibrancy(win, true, 'darwin')
    applyMainWindowVibrancy(win, true, 'darwin')
    expect(applyMainWindowVibrancy(win, false, 'darwin')).toBe(false)
    expect(win.setVibrancy).toHaveBeenLastCalledWith(null)
    expect(color()).toBe('#333333')
  })

  it('keeps a transparent window transparent after turning off', () => {
    const {win, color} = fakeWindow('#00000000')
    applyMainWindowVibrancy(win, true, 'darwin')
    applyMainWindowVibrancy(win, false, 'darwin')
    expect(color()).toBe('#00000000')
  })

  it('accepts only a literal true', () => {
    const {win} = fakeWindow()
    expect(applyMainWindowVibrancy(win, 'yes', 'darwin')).toBe(false)
    expect(win.setVibrancy).toHaveBeenCalledWith(null)
  })

  it('does nothing on other systems or without a live window', () => {
    const {win} = fakeWindow()
    expect(applyMainWindowVibrancy(win, true, 'win32')).toBe(false)
    expect(applyMainWindowVibrancy(null, true, 'darwin')).toBe(false)
    win.isDestroyed.mockReturnValue(true)
    expect(applyMainWindowVibrancy(win, true, 'darwin')).toBe(false)
    expect(win.setVibrancy).not.toHaveBeenCalled()
  })
})
