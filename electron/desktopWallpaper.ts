import {execFileSync} from 'child_process'
import fs from 'fs'
import os from 'os'
import path from 'path'
import {nativeImage, screen, type BrowserWindow} from 'electron'

export type SidebarWallpaperBackdrop = {
  dataUrl: string
  screenX: number
  screenY: number
  screenWidth: number
  screenHeight: number
  windowX: number
  windowY: number
}

const RASTER_EXT = new Set(['.jpg', '.jpeg', '.png', '.webp', '.gif', '.bmp'])

/** Resolve the current desktop picture path (macOS / Windows). */
export function resolveDesktopWallpaperPath(
  platform: NodeJS.Platform = process.platform,
  run: typeof execFileSync = execFileSync,
  exists: (path: string) => boolean = (p) => fs.existsSync(p),
): string | null {
  if (platform === 'darwin') {
    // Prefer NSWorkspace: System Events / AppleScript needs Automation TCC and often fails in Electron.
    try {
      const out = run('/usr/bin/swift', ['-e', [
        'import AppKit',
        'if let url = NSWorkspace.shared.desktopImageURL(for: NSScreen.main!) {',
        '  print(url.path)',
        '} else { print("") }',
      ].join('\n')], {encoding: 'utf8', timeout: 30000}).trim()
      if (out && exists(out)) return out
    } catch {
      // Swift toolchain missing or wallpaper is a dynamic item without a file URL.
    }
    try {
      const out = run('osascript', [
        '-e',
        'tell application "System Events" to tell current desktop to get picture as text',
      ], {encoding: 'utf8', timeout: 2500}).trim()
      if (out && exists(out)) return out
    } catch {
      // Automation permission denied — ignore.
    }
    return null
  }

  if (platform === 'win32') {
    try {
      const out = run('reg', [
        'query',
        'HKCU\\Control Panel\\Desktop',
        '/v',
        'WallPaper',
      ], {encoding: 'utf8', timeout: 2500})
      const match = out.match(/WallPaper\s+REG_\w+\s+(.+)/i)
      const wallpaper = match?.[1]?.trim().replace(/^"|"$/g, '')
      if (wallpaper && exists(wallpaper)) return wallpaper
    } catch {
      // Transcoded wallpaper cache may be elsewhere; ignore.
    }
    return null
  }

  return null
}

/**
 * HEIC / TIFF wallpapers are common on macOS; Electron's nativeImage may not decode them.
 * Convert through `sips` to a temp JPEG when needed.
 */
export function ensureRasterWallpaperPath(
  filePath: string,
  platform: NodeJS.Platform = process.platform,
  run: typeof execFileSync = execFileSync,
): string | null {
  const ext = path.extname(filePath).toLowerCase()
  if (RASTER_EXT.has(ext)) return filePath
  if (platform !== 'darwin') return filePath
  try {
    const tmp = path.join(os.tmpdir(), `mediachips-wallpaper-${process.pid}.jpg`)
    run('/usr/bin/sips', ['-s', 'format', 'jpeg', '-Z', '1600', filePath, '--out', tmp], {
      encoding: 'utf8',
      timeout: 30000,
    })
    return fs.existsSync(tmp) ? tmp : null
  } catch {
    return null
  }
}

/** Downscale a wallpaper for a CSS sidebar backdrop (keeps IPC payloads modest). */
export function wallpaperToDataUrl(
  filePath: string,
  createFromPath: typeof nativeImage.createFromPath = nativeImage.createFromPath.bind(nativeImage),
): string | null {
  try {
    const image = createFromPath(filePath)
    if (image.isEmpty()) return null
    const {width, height} = image.getSize()
    const maxEdge = 1600
    const scale = Math.min(1, maxEdge / Math.max(width, height, 1))
    const sized = scale < 1
      ? image.resize({
        width: Math.max(1, Math.round(width * scale)),
        height: Math.max(1, Math.round(height * scale)),
        quality: 'good',
      })
      : image
    // JPEG data-URLs stay small enough for a CSS custom property; PNG toDataURL is multi-MB.
    const jpeg = sized.toJPEG(72)
    return `data:image/jpeg;base64,${Buffer.from(jpeg).toString('base64')}`
  } catch {
    return null
  }
}

/**
 * Wallpaper slice aligned to the window's display, for a frosted sidebar that tracks the
 * desktop without Electron setVibrancy (which collapses the drawer flex column).
 */
export function getSidebarWallpaperBackdrop(
  win: BrowserWindow | null,
  platform: NodeJS.Platform = process.platform,
): SidebarWallpaperBackdrop | null {
  if (!win || win.isDestroyed()) return null
  if (platform !== 'darwin' && platform !== 'win32') return null

  const filePath = resolveDesktopWallpaperPath(platform)
  if (!filePath) return null
  const raster = ensureRasterWallpaperPath(filePath, platform)
  if (!raster) return null
  const dataUrl = wallpaperToDataUrl(raster)
  if (!dataUrl) return null

  const bounds = win.getBounds()
  const display = screen.getDisplayMatching(bounds)
  return {
    dataUrl,
    screenX: display.bounds.x,
    screenY: display.bounds.y,
    screenWidth: display.bounds.width,
    screenHeight: display.bounds.height,
    windowX: bounds.x,
    windowY: bounds.y,
  }
}
