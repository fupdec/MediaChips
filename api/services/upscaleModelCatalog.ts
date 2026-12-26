import fs from 'fs'
import path from 'path'
import {randomUUID} from 'crypto'
import type {ApiDb} from '../types/db'
import {downloadHttpFileWithRetries} from './httpFileDownload'
import {getModelsRoot} from './tagImageAiUpscale'
import {
  UPSCALE_MODEL_CATALOG,
  findUpscaleCatalogModel,
  type UpscaleCatalogModel,
  type UpscaleCatalogModelStatus,
} from '../../shared/upscaleModelCatalog'

type Progress = (loaded: number, total: number | null) => void
type Download = {
  loaded: number
  total: number | null
  controller: AbortController
  listeners: Set<Progress>
  promise: Promise<void>
}

const downloads = new Map<string, Download>()
const lastErrors = new Map<string, string>()

/** realesrgan-ncnn-vulkan refuses a `-m` folder whose path does not contain "models". */
export function getUpscaleCatalogDir(db: ApiDb): string {
  return path.join(getModelsRoot(db), 'models', 'upscale-catalog')
}

function filesOf(dir: string, model: UpscaleCatalogModel) {
  return {param: path.join(dir, `${model.file}.param`), bin: path.join(dir, `${model.file}.bin`)}
}

export function isUpscaleCatalogModelInstalled(db: ApiDb, model: UpscaleCatalogModel): boolean {
  const files = filesOf(getUpscaleCatalogDir(db), model)
  try {
    return fs.statSync(files.param).isFile() && fs.statSync(files.bin).size === model.binBytes
  } catch {
    return false
  }
}

async function download(db: ApiDb, model: UpscaleCatalogModel, state: Download): Promise<void> {
  const dir = getUpscaleCatalogDir(db)
  const files = filesOf(dir, model)
  const token = randomUUID()
  const paramPart = path.join(dir, `.${model.file}.${token}.param.part`)
  const binPart = path.join(dir, `.${model.file}.${token}.bin.part`)
  const common = {headers: {Accept: '*/*'}, maxRedirects: 8, attempts: 4, retryDelayMs: 1000, signal: state.controller.signal}
  try {
    await downloadHttpFileWithRetries(model.paramUrl, paramPart, {...common, errorLabel: `${model.name} (.param)`, timeoutMs: 60_000, minBytes: 1024})
    await downloadHttpFileWithRetries(model.binUrl, binPart, {
      ...common,
      errorLabel: `${model.name} (.bin)`,
      timeoutMs: 180_000,
      minBytes: model.binBytes,
      onProgress: (loaded, total) => {
        state.loaded = loaded
        state.total = total ?? model.binBytes
        for (const listener of state.listeners) listener(state.loaded, state.total)
      },
    })
    if (state.controller.signal.aborted) throw new Error('Model download cancelled')
    if (fs.statSync(binPart).size !== model.binBytes) throw new Error(`${model.name} download has an unexpected size`)
    await fs.promises.rename(paramPart, files.param)
    await fs.promises.rename(binPart, files.bin)
  } finally {
    await fs.promises.rm(paramPart, {force: true}).catch(() => undefined)
    await fs.promises.rm(binPart, {force: true}).catch(() => undefined)
  }
}

/** One download per model; later callers join it instead of starting a second one. */
function startDownload(db: ApiDb, model: UpscaleCatalogModel): Download {
  const running = downloads.get(model.key)
  if (running) return running
  lastErrors.delete(model.key)
  const state = {loaded: 0, total: null, controller: new AbortController(), listeners: new Set()} as unknown as Download
  state.promise = download(db, model, state)
    .catch((error) => {
      if (!state.controller.signal.aborted) lastErrors.set(model.key, error instanceof Error ? error.message : String(error))
      throw error
    })
    .finally(() => { downloads.delete(model.key) })
  state.promise.catch(() => undefined)
  downloads.set(model.key, state)
  return state
}

export function startUpscaleCatalogDownload(db: ApiDb, key: string): void {
  const model = findUpscaleCatalogModel(key)
  if (!model) throw new Error('Unknown upscale model')
  if (!isUpscaleCatalogModelInstalled(db, model)) startDownload(db, model)
}

/**
 * Downloads the model if needed and returns what the engine needs to run it.
 * Cancelling `signal` stops waiting but leaves the shared download running for other callers.
 */
export async function ensureUpscaleCatalogModel(
  db: ApiDb,
  key: string,
  options: {signal?: AbortSignal; onProgress?: Progress} = {},
): Promise<{model: string; modelScale: number; modelsDir: string}> {
  const model = findUpscaleCatalogModel(key)
  if (!model) throw new Error('Unknown upscale model')
  const result = {model: model.file, modelScale: model.scale, modelsDir: getUpscaleCatalogDir(db)}
  if (isUpscaleCatalogModelInstalled(db, model)) return result
  const state = startDownload(db, model)
  const listener = options.onProgress
  if (listener) {
    state.listeners.add(listener)
    listener(state.loaded, state.total)
  }
  try {
    await new Promise<void>((resolve, reject) => {
      const onAbort = () => reject(new Error('Upscale cancelled'))
      if (options.signal?.aborted) return onAbort()
      options.signal?.addEventListener('abort', onAbort, {once: true})
      state.promise.then(resolve, reject).finally(() => options.signal?.removeEventListener('abort', onAbort))
    })
  } finally {
    if (listener) state.listeners.delete(listener)
  }
  if (!isUpscaleCatalogModelInstalled(db, model)) throw new Error(`${model.name} could not be installed`)
  return result
}

export function listUpscaleCatalogStatus(db: ApiDb): UpscaleCatalogModelStatus[] {
  return UPSCALE_MODEL_CATALOG.map((model) => {
    const running = downloads.get(model.key)
    const status: UpscaleCatalogModelStatus = {key: model.key, installed: !running && isUpscaleCatalogModelInstalled(db, model)}
    if (running) {
      status.downloading = true
      status.downloadPercent = running.total ? Math.min(100, Math.round(running.loaded / running.total * 100)) : null
    }
    const error = lastErrors.get(model.key)
    if (error && !status.installed) status.error = error
    return status
  })
}

/** Stops a running download of the model, then removes its files. */
export async function deleteUpscaleCatalogModel(db: ApiDb, key: string): Promise<void> {
  const model = findUpscaleCatalogModel(key)
  if (!model) throw new Error('Unknown upscale model')
  const running = downloads.get(model.key)
  if (running) {
    running.controller.abort()
    await running.promise.catch(() => undefined)
  }
  lastErrors.delete(model.key)
  const files = filesOf(getUpscaleCatalogDir(db), model)
  await fs.promises.rm(files.param, {force: true})
  await fs.promises.rm(files.bin, {force: true})
}
