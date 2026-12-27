import {execFile} from 'child_process'
import fs from 'fs'
import path from 'path'
import {promisify} from 'util'

const execFileAsync = promisify(execFile)

export type LocalVolumeObservation = {
  id: string
  mountPath: string
  label?: string
}

export type LocalVolumeRuntime = {
  read(targetPath: string): Promise<LocalVolumeObservation | null>
  list(): Promise<LocalVolumeObservation[]>
}

const COMMAND_TIMEOUT_MS = 2500

export function isLocalFsPath(value: string) {
  return path.isAbsolute(value) && !value.includes('://') && !value.includes('!/') && !/[\x00-\x1f]/.test(value)
}

export function pathIsInside(child: string, parent: string) {
  const relative = path.relative(normalizeFsPath(parent), normalizeFsPath(child))
  return relative === '' || (!relative.startsWith('..') && !path.isAbsolute(relative))
}

export function relativeToMount(targetPath: string, mountPath: string) {
  const relative = path.relative(normalizeFsPath(mountPath), normalizeFsPath(targetPath))
  return relative === '' ? '' : relative
}

export function joinMount(mountPath: string, relativePath: string) {
  return relativePath ? path.normalize(path.join(mountPath, relativePath)) : path.normalize(mountPath)
}

export function remapUnderMount(value: string, oldMount: string, newMount: string) {
  if (!isLocalFsPath(value) || !pathIsInside(value, oldMount)) return value
  return joinMount(newMount, relativeToMount(value, oldMount))
}

function normalizeFsPath(value: string) {
  const normalized = path.normalize(value)
  return process.platform === 'win32' ? normalized.toLowerCase() : normalized
}

function nearestExisting(targetPath: string) {
  let current = path.resolve(targetPath)
  for (;;) {
    try {
      fs.accessSync(current)
      return current
    } catch {
      const parent = path.dirname(current)
      if (parent === current) return null
      current = parent
    }
  }
}

function userFacingMount(mountPath: string) {
  if (process.platform === 'darwin' && mountPath === '/System/Volumes/Data') return '/'
  return mountPath
}

async function run(command: string, args: string[]) {
  const {stdout} = await execFileAsync(command, args, {timeout: COMMAND_TIMEOUT_MS, windowsHide: true, maxBuffer: 2 * 1024 * 1024})
  return String(stdout)
}

async function darwinVolume(targetPath: string): Promise<LocalVolumeObservation | null> {
  const existing = nearestExisting(targetPath)
  if (!existing) return null
  const df = await run('df', ['-P', existing])
  const lines = df.trim().split('\n')
  const line = lines[lines.length - 1]
  // `Mounted on` is the remainder of the line and may contain spaces.
  const mountPoint = line?.trim().split(/\s+/).slice(5).join(' ')
  if (!mountPoint) return null
  const infoTarget = mountPoint === '/' ? '/System/Volumes/Data' : mountPoint
  const info = await run('diskutil', ['info', infoTarget])
  const id = info.match(/Volume UUID:\s+(\S+)/i)?.[1]
  if (!id) return null
  const label = info.match(/Volume Name:\s+(.+)/i)?.[1]?.trim()
  return {id, mountPath: userFacingMount(mountPoint), ...(label ? {label} : {})}
}

function linuxMounts() {
  const text = fs.readFileSync('/proc/self/mountinfo', 'utf8')
  const mounts: Array<{source: string; mountPath: string}> = []
  for (const line of text.split('\n')) {
    if (!line) continue
    const parts = line.split(' ')
    const mountPath = parts[4]?.replace(/\\([0-7]{3})/g, (_, oct) => String.fromCharCode(parseInt(oct, 8)))
    const separator = parts.indexOf('-')
    const source = separator >= 0 ? parts[separator + 2] : ''
    if (mountPath) mounts.push({source: source || '', mountPath})
  }
  return mounts
}

function linuxUuid(source: string) {
  try {
    const resolved = fs.realpathSync(source)
    const directory = '/dev/disk/by-uuid'
    for (const name of fs.readdirSync(directory)) {
      try {
        if (fs.realpathSync(path.join(directory, name)) === resolved) return name
      } catch { /* Skip dangling UUID links. */ }
    }
  } catch { /* Fall through to blkid. */ }
  return null
}

async function linuxVolume(targetPath: string): Promise<LocalVolumeObservation | null> {
  const existing = nearestExisting(targetPath)
  if (!existing) return null
  const resolved = fs.realpathSync(existing)
  const match = linuxMounts()
    .filter(entry => pathIsInside(resolved, entry.mountPath) || pathIsInside(existing, entry.mountPath))
    .sort((a, b) => b.mountPath.length - a.mountPath.length)[0]
  if (!match) return null
  let id = linuxUuid(match.source)
  if (!id) {
    try {
      const blkid = await run('blkid', ['-s', 'UUID', '-o', 'value', match.source])
      id = blkid.trim() || null
    } catch { id = null }
  }
  if (!id) return null
  return {id, mountPath: match.mountPath}
}

async function windowsVolume(targetPath: string): Promise<LocalVolumeObservation | null> {
  const existing = nearestExisting(targetPath)
  if (!existing) return null
  const root = path.parse(path.resolve(existing)).root
  if (!root) return null
  const letter = root.replace(/[:\\/]/g, '')
  if (!letter) return null
  try {
    const stdout = await run('powershell.exe', ['-NoProfile', '-Command',
      `(Get-Volume -DriveLetter '${letter}').UniqueId`])
    const id = stdout.trim()
    if (!id) return null
    let label: string | undefined
    try {
      label = (await run('powershell.exe', ['-NoProfile', '-Command',
        `(Get-Volume -DriveLetter '${letter}').FileSystemLabel`])).trim() || undefined
    } catch { /* Label is optional. */ }
    return {id, mountPath: root, ...(label ? {label} : {})}
  } catch {
    return null
  }
}

let listedCache: {at: number; volumes: LocalVolumeObservation[]} | undefined
const LIST_CACHE_MS = 4000

export async function readLocalVolume(targetPath: string): Promise<LocalVolumeObservation | null> {
  if (!isLocalFsPath(targetPath)) return null
  try {
    const listed = listedCache && Date.now() - listedCache.at < LIST_CACHE_MS ? listedCache.volumes : null
    const matched = listed ? matchVolumeForPath(targetPath, listed) : null
    if (matched) return matched
    if (process.platform === 'darwin') return await darwinVolume(targetPath)
    if (process.platform === 'linux') return await linuxVolume(targetPath)
    if (process.platform === 'win32') return await windowsVolume(targetPath)
    return null
  } catch {
    return null
  }
}

async function listDarwinVolumes() {
  const mounts = new Set<string>(['/'])
  try {
    for (const name of fs.readdirSync('/Volumes')) {
      if (name.startsWith('.')) continue
      mounts.add(path.join('/Volumes', name))
    }
  } catch { /* /Volumes may be unreadable in a sandbox. */ }
  const volumes: LocalVolumeObservation[] = []
  for (const mountPath of mounts) {
    try {
      const volume = await darwinVolume(mountPath)
      if (volume) volumes.push(volume)
    } catch { /* A single unreadable mount must not hide the others. */ }
  }
  return volumes
}

async function listLinuxVolumes() {
  const volumes: LocalVolumeObservation[] = []
  for (const mount of linuxMounts()) {
    const volume = await linuxVolume(mount.mountPath)
    if (volume) volumes.push(volume)
  }
  return volumes
}

async function listWindowsVolumes() {
  const volumes: LocalVolumeObservation[] = []
  for (let code = 65; code <= 90; code++) {
    const mountPath = `${String.fromCharCode(code)}:\\`
    if (!fs.existsSync(mountPath)) continue
    const volume = await windowsVolume(mountPath)
    if (volume) volumes.push(volume)
  }
  return volumes
}

export async function listLocalVolumes(): Promise<LocalVolumeObservation[]> {
  if (listedCache && Date.now() - listedCache.at < LIST_CACHE_MS) return listedCache.volumes
  try {
    const volumes = process.platform === 'darwin' ? await listDarwinVolumes()
      : process.platform === 'linux' ? await listLinuxVolumes()
      : process.platform === 'win32' ? await listWindowsVolumes()
      : []
    listedCache = {at: Date.now(), volumes}
    return volumes
  } catch {
    return listedCache?.volumes || []
  }
}

export const productionLocalVolumeRuntime: LocalVolumeRuntime = {
  read: readLocalVolume,
  list: listLocalVolumes,
}

export function matchVolumeForPath(targetPath: string, volumes: LocalVolumeObservation[]) {
  return volumes
    .filter(volume => pathIsInside(targetPath, volume.mountPath))
    .sort((a, b) => b.mountPath.length - a.mountPath.length)[0] || null
}
