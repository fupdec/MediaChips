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

export function isVolumePath(value: string) {
  return isLocalFsPath(value) && !/^[\\/]{2}/.test(value)
}

export function createVolumeLister(load: () => Promise<LocalVolumeObservation[]>, now = Date.now) {
  let cached: LocalVolumeObservation[] = []
  let expires = -Infinity
  let pending: Promise<LocalVolumeObservation[]> | undefined
  const list = () => {
    if (pending) return pending
    if (now() < expires) return Promise.resolve(cached)
    pending = load().catch(() => []).then(volumes => {
      // Never use a stale drive letter after a failed inventory.
      cached = volumes
      expires = now() + 30_000
      return cached
    }).finally(() => { pending = undefined })
    return pending
  }
  return Object.assign(list, {peek: () => now() < expires ? cached : []})
}

export async function readLocalVolume(targetPath: string): Promise<LocalVolumeObservation | null> {
  if (!isVolumePath(targetPath)) return null
  try {
    if (process.platform === 'win32') return matchVolumeForPath(targetPath, await listLocalVolumes())
    const matched = matchVolumeForPath(targetPath, listLocalVolumes.peek())
    if (matched) return matched
    if (process.platform === 'darwin') return await darwinVolume(targetPath)
    if (process.platform === 'linux') return await linuxVolume(targetPath)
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

export async function listWindowsVolumes(execute = run): Promise<LocalVolumeObservation[]> {
  const text = await execute('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command',
    '[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; Get-Volume -ErrorAction Stop | Where-Object { $_.DriveLetter } | Select-Object @{Name="DriveLetter";Expression={[string]$_.DriveLetter}},UniqueId,FileSystemLabel | ConvertTo-Json -Compress'])
  if (!text.trim()) return []
  const result = JSON.parse(text.replace(/^\uFEFF/, ''))
  const volumes: LocalVolumeObservation[] = []
  for (const row of Array.isArray(result) ? result : [result]) {
    if (typeof row?.DriveLetter !== 'string' || !/^[a-z]$/i.test(row.DriveLetter)) continue
    const id = typeof row.UniqueId === 'string' && row.UniqueId.trim()
    if (!id) continue
    const label = typeof row.FileSystemLabel === 'string' && row.FileSystemLabel.trim()
    volumes.push({id, mountPath: row.DriveLetter.toUpperCase() + ':\\', ...(label ? {label} : {})})
  }
  return volumes
}

export const listLocalVolumes = createVolumeLister(async () => {
  if (process.platform === 'darwin') return listDarwinVolumes()
  if (process.platform === 'linux') return listLinuxVolumes()
  if (process.platform === 'win32') return listWindowsVolumes()
  return []
})

export const productionLocalVolumeRuntime: LocalVolumeRuntime = {
  read: readLocalVolume,
  list: listLocalVolumes,
}

export function matchVolumeForPath(targetPath: string, volumes: LocalVolumeObservation[]) {
  return volumes
    .filter(volume => pathIsInside(targetPath, volume.mountPath))
    .sort((a, b) => b.mountPath.length - a.mountPath.length)[0] || null
}
