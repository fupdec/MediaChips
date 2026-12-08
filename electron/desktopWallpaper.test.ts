import fs from 'fs'
import {describe, it, expect, vi} from 'vitest'
import {
  ensureRasterWallpaperPath,
  resolveDesktopWallpaperPath,
  wallpaperToDataUrl,
} from './desktopWallpaper'

describe('resolveDesktopWallpaperPath', () => {
  it('reads the macOS desktop picture via NSWorkspace (swift)', () => {
    const run = vi.fn((cmd: string) => {
      if (cmd === '/usr/bin/swift') return '/Users/vit/Pictures/wall.jpg\n'
      throw new Error('no osascript')
    })
    const exists = vi.fn((path: string) => path === '/Users/vit/Pictures/wall.jpg')
    expect(resolveDesktopWallpaperPath('darwin', run as never, exists)).toBe('/Users/vit/Pictures/wall.jpg')
    expect(run).toHaveBeenCalledWith('/usr/bin/swift', expect.any(Array), expect.any(Object))
  })

  it('reads the Windows wallpaper from the registry', () => {
    const run = vi.fn(() => `
HKEY_CURRENT_USER\\Control Panel\\Desktop
    WallPaper    REG_SZ    C:\\Users\\vit\\wall.png
`)
    const exists = vi.fn((path: string) => path === 'C:\\Users\\vit\\wall.png')
    expect(resolveDesktopWallpaperPath('win32', run as never, exists)).toBe('C:\\Users\\vit\\wall.png')
  })

  it('returns null on Linux or when the file is missing', () => {
    expect(resolveDesktopWallpaperPath('linux', vi.fn() as never, () => true)).toBe(null)
    const run = vi.fn(() => '/missing.jpg\n')
    expect(resolveDesktopWallpaperPath('darwin', run as never, () => false)).toBe(null)
  })
})

describe('ensureRasterWallpaperPath', () => {
  it('passes JPEG/PNG through unchanged', () => {
    expect(ensureRasterWallpaperPath('/a.jpg', 'darwin', vi.fn() as never)).toBe('/a.jpg')
    expect(ensureRasterWallpaperPath('/a.png', 'win32', vi.fn() as never)).toBe('/a.png')
  })

  it('converts HEIC with sips on macOS', () => {
    const run = vi.fn()
    const existsSync = vi.spyOn(fs, 'existsSync').mockReturnValue(true)
    try {
      const out = ensureRasterWallpaperPath('/a.heic', 'darwin', run as never)
      expect(run).toHaveBeenCalledWith('/usr/bin/sips', expect.arrayContaining(['/a.heic']), expect.any(Object))
      expect(out).toMatch(/mediachips-wallpaper-\d+\.jpg$/)
    } finally {
      existsSync.mockRestore()
    }
  })
})

describe('wallpaperToDataUrl', () => {
  it('returns null for an empty image', () => {
    const createFromPath = vi.fn(() => ({
      isEmpty: () => true,
      getSize: () => ({width: 0, height: 0}),
      resize: vi.fn(),
      toDataURL: vi.fn(),
    }))
    expect(wallpaperToDataUrl('/x.jpg', createFromPath as never)).toBe(null)
  })

  it('downscales a large wallpaper before encoding as JPEG', () => {
    const resized = {
      toJPEG: vi.fn(() => Buffer.from('abc')),
    }
    const image = {
      isEmpty: () => false,
      getSize: () => ({width: 4000, height: 2000}),
      resize: vi.fn(() => resized),
      toDataURL: vi.fn(),
    }
    const createFromPath = vi.fn(() => image)
    expect(wallpaperToDataUrl('/big.jpg', createFromPath as never)).toBe('data:image/jpeg;base64,YWJj')
    expect(image.resize).toHaveBeenCalledWith({width: 1600, height: 800, quality: 'good'})
    expect(resized.toJPEG).toHaveBeenCalledWith(72)
  })
})
