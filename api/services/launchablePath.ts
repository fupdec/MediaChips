import fs from 'fs'
import path from 'path'

/**
 * Extensions the OS would run rather than display. Opening such a file reveals it
 * in its folder instead of launching it, so a crafted library entry, injected
 * markup or a LAN client cannot start a program on this computer.
 */
const LAUNCHABLE_EXTENSIONS = new Set([
  // Windows
  '.exe', '.com', '.bat', '.cmd', '.msi', '.msp', '.scr', '.pif', '.cpl', '.hta', '.jar',
  '.js', '.jse', '.vbs', '.vbe', '.wsf', '.wsh', '.ps1', '.psm1', '.reg', '.lnk', '.url',
  '.appref-ms', '.application', '.gadget', '.inf', '.settingcontent-ms', '.msc', '.chm',
  // macOS
  '.app', '.command', '.tool', '.pkg', '.mpkg', '.workflow', '.terminal', '.scpt', '.scptd', '.applescript',
  '.fileloc', '.webloc', '.inetloc', '.prefpane', '.mobileconfig',
  // Linux / Unix
  '.sh', '.bash', '.zsh', '.csh', '.ksh', '.run', '.bin', '.desktop', '.appimage', '.deb', '.rpm', '.py', '.pl', '.rb',
])

/** Lower-case extension; a trailing separator is ignored, so "/Applications/Foo.app/" is ".app". */
export function extensionOf(target: string): string {
  const trimmed = target.replace(/[\\/]+$/, '')
  const base = trimmed.split(/[\\/]/).pop() || ''
  return path.extname(base).toLowerCase()
}

export function isLaunchablePath(target: string): boolean {
  // Windows drops trailing dots and spaces from names: "run.bat. " still runs run.bat.
  return LAUNCHABLE_EXTENSIONS.has(extensionOf(target))
    || LAUNCHABLE_EXTENSIONS.has(extensionOf(target.replace(/[. ]+$/, '')))
}

/**
 * Stricter check for requests that arrive over HTTP: also follows symlinks, and counts
 * files without an extension, because macOS runs an extensionless executable in Terminal.
 */
export function mayLaunchProgram(target: string): boolean {
  if (isLaunchablePath(target)) return true
  try {
    const real = fs.realpathSync.native(target)
    if (isLaunchablePath(real)) return true
    return !extensionOf(real) && fs.statSync(real).isFile()
  } catch {
    // Missing or unreadable: there is nothing to run, the open itself will fail.
    return false
  }
}
