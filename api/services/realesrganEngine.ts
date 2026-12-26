import fs from 'fs'
import path from 'path'
import {randomUUID} from 'crypto'
import type {ApiDb} from '../types/db'
import {REALESRGAN_NCNN_BUILD, getRealesrganZipBytes, getRealesrganZipFileName, getRealesrganZipUrl} from './realesrganDownload'
import {
  TAG_AI_UPSCALE_DOWNLOAD_SIZE_MB,
  downloadFile,
  extractZip,
  findUpscalerBinary,
  getModelsRoot,
  getTagUpscaleZipCacheDir,
} from './tagImageAiUpscale'

/** Same portable package as the tag image upscaler; it ships the binary and the models. */
export const REALESRGAN_ENGINE_DOWNLOAD_SIZE_MB = TAG_AI_UPSCALE_DOWNLOAD_SIZE_MB

export type RealesrganEngine = {binaryPath: string; modelsDir: string}

/** Kept between runs (unlike the tag upscaler's temp folder) so video jobs start without a download. */
export function getRealesrganEngineRoot(db: ApiDb): string {
  return path.join(getModelsRoot(db), 'models', 'realesrgan-ncnn')
}

function engineDir(db: ApiDb): string {
  return path.join(getRealesrganEngineRoot(db), REALESRGAN_NCNN_BUILD)
}

function usableZip(zipPath: string): boolean {
  try {
    return fs.statSync(zipPath).size === getRealesrganZipBytes()
  } catch {
    return false
  }
}

async function locateEngine(dir: string): Promise<RealesrganEngine | null> {
  if (!fs.existsSync(dir)) return null
  try {
    const binaryPath = await findUpscalerBinary(dir)
    const modelsDir = path.join(path.dirname(binaryPath), 'models')
    if (!fs.existsSync(modelsDir)) return null
    return {binaryPath, modelsDir}
  } catch {
    return null
  }
}

export async function findInstalledRealesrganEngine(db: ApiDb): Promise<RealesrganEngine | null> {
  return locateEngine(engineDir(db))
}

export function hasRealesrganModel(engine: RealesrganEngine, model: string, modelScale: number): boolean {
  const names = [`${model}.param`, `${model}-x${modelScale}.param`]
  return names.some((name) => fs.existsSync(path.join(engine.modelsDir, name)))
}

type Progress = (loaded: number, total: number | null) => void
type Install = {controller: AbortController; listeners: Set<Progress>; waiting: number; promise: Promise<RealesrganEngine>}
/** By engine folder: another library can keep its models elsewhere. */
const installs = new Map<string, Install>()

async function install(
  db: ApiDb,
  onProgress: Progress,
  signal: AbortSignal,
): Promise<RealesrganEngine> {
  const target = engineDir(db)
  const root = getRealesrganEngineRoot(db)
  fs.mkdirSync(root, {recursive: true})

  const zipName = getRealesrganZipFileName()
  const tagCacheZip = path.join(getTagUpscaleZipCacheDir(db), zipName)
  const ownZip = path.join(root, '.download', zipName)
  let zipPath = usableZip(tagCacheZip) ? tagCacheZip : ownZip
  if (!usableZip(zipPath)) {
    zipPath = ownZip
    await downloadFile(getRealesrganZipUrl(), zipPath, onProgress, signal)
    if (!usableZip(zipPath)) {
      await fs.promises.rm(zipPath, {force: true})
      throw new Error('Real-ESRGAN package has an unexpected size. Try the download again.')
    }
  }
  if (signal.aborted) throw new Error('Upscale cancelled')

  const staging = path.join(root, `.extract-${randomUUID()}`)
  try {
    try {
      await extractZip(zipPath, staging)
    } catch (error) {
      // A damaged package would fail every later attempt too; the next one downloads it again.
      await fs.promises.rm(zipPath, {force: true}).catch(() => undefined)
      throw error
    }
    const staged = await locateEngine(staging)
    if (!staged) throw new Error('Real-ESRGAN binary or models not found in downloaded package')
    await fs.promises.rm(target, {recursive: true, force: true})
    await fs.promises.rename(staging, target)
  } finally {
    await fs.promises.rm(staging, {recursive: true, force: true}).catch(() => undefined)
  }
  if (zipPath === ownZip) await fs.promises.rm(path.dirname(ownZip), {recursive: true, force: true}).catch(() => undefined)

  const engine = await locateEngine(target)
  if (!engine) throw new Error('Real-ESRGAN engine could not be installed')
  if (process.platform !== 'win32') {
    try {
      fs.chmodSync(engine.binaryPath, 0o755)
    } catch {
      // exec may still work
    }
  }
  return engine
}

/**
 * One install at a time; concurrent jobs share the same download. Cancelling one job only stops its own
 * waiting: the download is stopped when nobody needs it any more.
 */
export async function ensureRealesrganEngine(
  db: ApiDb,
  options: {onProgress?: Progress; signal?: AbortSignal} = {},
): Promise<RealesrganEngine> {
  const existing = await findInstalledRealesrganEngine(db)
  if (existing) return existing
  const {signal, onProgress} = options
  if (signal?.aborted) throw new Error('Upscale cancelled')

  const key = engineDir(db)
  let state = installs.get(key)
  // The last waiter left and the old download is still stopping: let it release its files first.
  while (state?.controller.signal.aborted) {
    const finished = await state.promise.catch(() => null)
    if (finished) return finished
    state = installs.get(key)
  }
  if (signal?.aborted) throw new Error('Upscale cancelled')
  if (!state) {
    const created = {controller: new AbortController(), listeners: new Set<Progress>(), waiting: 0} as Install
    created.promise = install(db, (loaded, total) => {
      for (const listener of created.listeners) listener(loaded, total)
    }, created.controller.signal).finally(() => { installs.delete(key) })
    created.promise.catch(() => undefined)
    installs.set(key, created)
    state = created
  }

  const current = state
  current.waiting += 1
  // Wrapped, so two jobs passing the same callback stay separate listeners.
  const listener: Progress = (loaded, total) => onProgress?.(loaded, total)
  current.listeners.add(listener)
  let onAbort: (() => void) | undefined
  try {
    return await new Promise<RealesrganEngine>((resolve, reject) => {
      onAbort = () => reject(new Error('Upscale cancelled'))
      signal?.addEventListener('abort', onAbort, {once: true})
      current.promise.then(resolve, reject)
    })
  } finally {
    if (onAbort) signal?.removeEventListener('abort', onAbort)
    current.listeners.delete(listener)
    current.waiting -= 1
    if (!current.waiting) current.controller.abort()
  }
}
