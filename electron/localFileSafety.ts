import path from 'path'

/**
 * Extensions the OS would run rather than display. `openPath` reveals such a
 * file in its folder instead of launching it, so a crafted library entry (or
 * injected markup driving the bridge) cannot start a program with one click.
 */
const LAUNCHABLE_EXTENSIONS = new Set([
  // Windows
  '.exe', '.com', '.bat', '.cmd', '.msi', '.msp', '.scr', '.pif', '.cpl', '.hta', '.jar',
  '.js', '.jse', '.vbs', '.vbe', '.wsf', '.wsh', '.ps1', '.psm1', '.reg', '.lnk', '.url',
  '.appref-ms', '.application', '.gadget', '.inf', '.settingcontent-ms',
  // macOS
  '.app', '.command', '.tool', '.pkg', '.mpkg', '.workflow', '.terminal', '.scpt', '.applescript', '.fileloc', '.webloc',
  // Linux / Unix
  '.sh', '.bash', '.zsh', '.csh', '.ksh', '.run', '.bin', '.desktop', '.appimage', '.deb', '.rpm', '.py', '.pl', '.rb',
])

const PREVIEW_IMAGE_EXTENSIONS = new Set(['.png', '.jpg', '.jpeg', '.webp', '.gif', '.bmp', '.avif'])

function extensionOf(target: string): string {
  // Strip trailing separators so "/Applications/Foo.app/" still reads as ".app".
  const trimmed = target.replace(/[\\/]+$/, '')
  const base = trimmed.split(/[\\/]/).pop() || ''
  return path.extname(base).toLowerCase()
}

export function isLaunchablePath(target: string): boolean {
  return LAUNCHABLE_EXTENSIONS.has(extensionOf(target))
}

/** Drag previews only ever read thumbnails; anything else stays unreadable from the renderer. */
export function isPreviewImagePath(target: string): boolean {
  return PREVIEW_IMAGE_EXTENSIONS.has(extensionOf(target))
}
