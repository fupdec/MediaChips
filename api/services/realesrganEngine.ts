import fs from 'fs'
import path from 'path'
import {randomUUID} from 'crypto'
import type {ApiDb} from '../types/db'
import {REALESRGAN_NCNN_BUILD, getRealesrganZipFileName, getRealesrganZipUrl} from './realesrganDownload'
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
const MIN_ZIP_BYTES = 20 * 1024 * 1024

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
    return fs.statSync(zipPath).size >= MIN_ZIP_BYTES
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

let installing: Promise<RealesrganEngine> | null = null

async function install(
  db: ApiDb,
  onProgress?: (loaded: number, total: number | null) => void,
  signal?: AbortSignal,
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
  }
  if (signal?.aborted) throw new Error('Upscale cancelled')

  const staging = path.join(root, `.extract-${randomUUID()}`)
  try {
    await extractZip(zipPath, staging)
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

/** One install at a time; concurrent jobs wait for the same download. */
export async function ensureRealesrganEngine(
  db: ApiDb,
  options: {onProgress?: (loaded: number, total: number | null) => void; signal?: AbortSignal} = {},
): Promise<RealesrganEngine> {
  const existing = await findInstalledRealesrganEngine(db)
  if (existing) return existing
  installing ??= install(db, options.onProgress, options.signal).finally(() => { installing = null })
  return installing
}
