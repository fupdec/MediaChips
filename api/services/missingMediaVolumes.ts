import {randomUUID} from 'node:crypto'
import {opendir, readFile, stat} from 'node:fs/promises'
import path from 'node:path'
import type {ApiDb} from '../types/db'
import {getVolumeRoot} from '../../shared/volumeRoot'
import {isRemoteMediaPath} from '../../shared/remoteMedia'
import {onLibraryRestoreStart} from './libraryMaintenance'

const PROBE_TIMEOUT_MS = 2000
const pendingProbes = new Map<string, Promise<boolean>>()

let restoreGeneration = 0
onLibraryRestoreStart(() => { restoreGeneration++ })
const libraryTokens = new WeakMap<object, {generation: number; path: string; token: string}>()

/** Opaque identity so a stale notification cannot change another library's cards. */
export function missingMediaLibraryToken(db: ApiDb): string {
  const current = libraryTokens.get(db.sqlite)
  const dbPath = db.path || ''
  if (current && current.generation === restoreGeneration && current.path === dbPath) return current.token
  const token = randomUUID()
  libraryTokens.set(db.sqlite, {generation: restoreGeneration, path: dbPath, token})
  return token
}

function actualPath(filePath: string): string {
  const archive = filePath.search(/\.zip!\//i)
  return archive >= 0 ? filePath.slice(0, archive + 4) : filePath
}

function isInside(filePath: string, root: string): boolean {
  if (!root || root === '/' || /^c:[\\/]?$/i.test(root)) return false
  const windows = /^[a-z]:[\\/]/i.test(root) || root.startsWith('\\\\')
  const normalize = (value: string) => windows ? value.replace(/\\/g, '/').toLowerCase() : value
  const file = normalize(filePath)
  const base = normalize(root).replace(/\/+$/, '')
  return file.startsWith(`${base}/`)
}

async function readLinuxMounts(): Promise<Set<string> | null> {
  if (process.platform !== 'linux') return null
  try {
    const text = await readFile('/proc/self/mountinfo', 'utf8')
    const mounts = new Set<string>()
    for (const line of text.split('\n')) {
      const mount = line.split(' ')[4]
      if (mount) mounts.add(mount.replace(/\\([0-7]{3})/g, (_, oct: string) => String.fromCharCode(parseInt(oct, 8))))
    }
    return mounts
  } catch {
    return null
  }
}

async function probeRoot(root: string, mounts: Promise<Set<string> | null>): Promise<boolean> {
  try {
    const info = await stat(root)
    if (!info.isDirectory()) return false
    const mounted = await mounts
    // Linux leaves the mount directory behind after unmounting a drive.
    if (mounted && !mounted.has(root)) {
      const directory = await opendir(root)
      try {
        if (await directory.read() === null) return false
      } finally {
        await directory.close().catch(() => {})
      }
    }
    return true
  } catch {
    return false
  }
}

async function isRootAvailable(root: string, mounts: Promise<Set<string> | null>): Promise<boolean> {
  let probe = pendingProbes.get(root)
  if (!probe) {
    probe = probeRoot(root, mounts).finally(() => { pendingProbes.delete(root) })
    pendingProbes.set(root, probe)
  }
  let timer: ReturnType<typeof setTimeout> | undefined
  try {
    return await Promise.race([
      probe,
      new Promise<boolean>(resolve => {
        timer = setTimeout(() => resolve(false), PROBE_TIMEOUT_MS)
        timer.unref?.()
      }),
    ])
  } finally {
    if (timer) clearTimeout(timer)
  }
}

export type DisconnectedDriveLookup = (filePath: string) => Promise<string | null>

/** Creates a per-operation lookup; each drive is probed at most once. */
export function createDisconnectedDriveLookup(
  db: ApiDb,
  probe?: (root: string) => Promise<boolean>,
): DisconnectedDriveLookup {
  let knownMounts: string[] | null = null
  let mounts: Promise<Set<string> | null> | null = null
  const results = new Map<string, Promise<boolean>>()

  const loadKnownMounts = () => {
    if (knownMounts) return knownMounts
    try {
      const rows = db.sqlite.prepare('SELECT mountPath FROM localVolumes').all() as Array<{mountPath: string}>
      knownMounts = [...new Set(rows.map(row => row.mountPath).filter(Boolean))]
        .filter(root => root !== '/' && !/^c:[\\/]?$/i.test(root))
        .sort((a, b) => b.length - a.length)
    } catch {
      knownMounts = []
    }
    return knownMounts
  }

  return async (filePath: string) => {
    if (!filePath || isRemoteMediaPath(filePath)) return null
    const actual = actualPath(filePath)
    let root = getVolumeRoot(actual)
    const known = loadKnownMounts().find(mount => isInside(actual, mount))
    if (known) root = known

    if (!probe && process.platform === 'linux') {
      mounts ??= readLinuxMounts()
      const current = await mounts
      // Docker commonly mounts a media folder directly at /media/<name>.
      const docker = actual.match(/^\/media\/[^/]+(?=\/)/)?.[0]
      if (!known && docker && current?.has(docker) && (!root || !current.has(root))) root = docker
    }

    if (!root) return null
    const comparableRoot = process.platform === 'win32' ? path.normalize(root) : root
    if (comparableRoot === actual) return null

    let available = results.get(root)
    if (!available) {
      if (probe) available = probe(root).catch(() => false)
      else {
        mounts ??= readLinuxMounts()
        available = isRootAvailable(root, mounts)
      }
      results.set(root, available)
    }
    return await available ? null : root
  }
}
