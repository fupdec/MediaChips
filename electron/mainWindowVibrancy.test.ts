import {describe, it, expect, vi} from 'vitest'
import {
  applyMainWindowVibrancy,
  supportsWindowsSidebarMaterial,
  type VibrancyWindow,
} from './mainWindowVibrancy'

function fakeWindow(background = '#333333') {
  let color = background
  const win = {
    isDestroyed: vi.fn(() => false),
    setVibrancy: vi.fn(),
    setBackgroundMaterial: vi.fn(),
    getBackgroundColor: vi.fn(() => color),
    setBackgroundColor: vi.fn((next: string) => { color = next }),
  } satisfies VibrancyWindow
  return {win, color: () => color}
}

describe('supportsWindowsSidebarMaterial', () => {
  it('needs Windows 11 22H2 or newer', () => {
    expect(supportsWindowsSidebarMaterial('win32', '10.0.22621')).toBe(true)
    expect(supportsWindowsSidebarMaterial('win32', '10.0.26100')).toBe(true)
    expect(supportsWindowsSidebarMaterial('win32', '10.0.19045')).toBe(false)
    expect(supportsWindowsSidebarMaterial('win32', '10.0.22000')).toBe(false)
    expect(supportsWindowsSidebarMaterial('darwin', '10.0.22621')).toBe(false)
  })
})

describe('applyMainWindowVibrancy', () => {
  it('turns on the sidebar material with a clear background on macOS', () => {
    const {win, color} = fakeWindow()
    expect(applyMainWindowVibrancy(win, true, 'darwin')).toBe(true)
    expect(win.setVibrancy).toHaveBeenCalledWith('under-window')
    expect(win.setBackgroundMaterial).not.toHaveBeenCalled()
    expect(color()).toBe('#00000000')
  })

  it('turns on Acrylic on supported Windows', () => {
    const {win, color} = fakeWindow()
    expect(applyMainWindowVibrancy(win, true, 'win32', '10.0.22631')).toBe(true)
    expect(win.setBackgroundMaterial).toHaveBeenCalledWith('acrylic')
    expect(win.setVibrancy).not.toHaveBeenCalled()
    expect(color()).toBe('#00000000')
  })

  it('leaves older Windows alone so the sidebar stays opaque', () => {
    const {win, color} = fakeWindow('#333333')
    expect(applyMainWindowVibrancy(win, true, 'win32', '10.0.19045')).toBe(false)
    expect(win.setBackgroundMaterial).not.toHaveBeenCalled()
    expect(color()).toBe('#333333')
  })

  it('restores the original background when turned off', () => {
    const {win, color} = fakeWindow('#333333')
    applyMainWindowVibrancy(win, true, 'darwin')
    applyMainWindowVibrancy(win, true, 'darwin')
    expect(applyMainWindowVibrancy(win, false, 'darwin')).toBe(false)
    expect(win.setVibrancy).toHaveBeenLastCalledWith(null)
    expect(color()).toBe('#333333')
  })

  it('restores the Windows background after Acrylic is cleared', () => {
    const {win, color} = fakeWindow('#222222')
    applyMainWindowVibrancy(win, true, 'win32', '10.0.22631')
    expect(applyMainWindowVibrancy(win, false, 'win32', '10.0.22631')).toBe(false)
    expect(win.setBackgroundMaterial).toHaveBeenLastCalledWith('none')
    expect(color()).toBe('#222222')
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
    expect(applyMainWindowVibrancy(win, true, 'linux')).toBe(false)
    expect(applyMainWindowVibrancy(null, true, 'darwin')).toBe(false)
    win.isDestroyed.mockReturnValue(true)
    expect(applyMainWindowVibrancy(win, true, 'darwin')).toBe(false)
    expect(win.setVibrancy).not.toHaveBeenCalled()
  })
})
