import fs from 'fs'
import path from 'path'
import {randomUUID} from 'crypto'
import {Transform, type Readable} from 'stream'
import {pipeline} from 'stream/promises'
import StreamZip from 'node-stream-zip'
import type {ApiDb} from '../types/db'
import {getModelsRoot} from './tagImageAiUpscale'
import {
  CUSTOM_UPSCALE_PARAM_MAX_BYTES,
  CUSTOM_UPSCALE_UPLOAD_MAX_BYTES,
  detectCustomUpscaleModelScale,
  inspectNcnnParam,
  isCustomUpscaleModelId,
  splitCustomUpscaleFileName,
  type CustomUpscaleModelInfo,
} from '../../shared/upscaleCustomModels'

const MIN_BIN_BYTES = 64 * 1024

/** Users may drop `name.param` + `name.bin` pairs here by hand; the folder is scanned on every listing. */
export function getCustomUpscaleModelsDir(db: ApiDb): string {
  return path.join(getModelsRoot(db), 'models', 'upscale-custom')
}

export function ensureCustomUpscaleModelsDir(db: ApiDb): string {
  const dir = getCustomUpscaleModelsDir(db)
  fs.mkdirSync(dir, {recursive: true})
  return dir
}

function fileSize(file: string): number | null {
  try {
    const stat = fs.statSync(file)
    return stat.isFile() ? stat.size : null
  } catch {
    return null
  }
}

async function readParamProblem(file: string): Promise<'format' | 'blobs' | null> {
  const size = fileSize(file)
  if (size == null || size > CUSTOM_UPSCALE_PARAM_MAX_BYTES) return 'format'
  const result = inspectNcnnParam(await fs.promises.readFile(file, 'utf8'))
  return result.ok ? null : result.problem
}

async function describeModel(dir: string, id: string): Promise<CustomUpscaleModelInfo> {
  const paramSize = fileSize(path.join(dir, `${id}.param`))
  const binSize = fileSize(path.join(dir, `${id}.bin`))
  const scale = detectCustomUpscaleModelScale(id)
  const info: CustomUpscaleModelInfo = {id, scale: scale ?? 4, sizeBytes: (paramSize ?? 0) + (binSize ?? 0), valid: false}
  if (!isCustomUpscaleModelId(id)) return {...info, problem: 'name'}
  if (paramSize == null) return {...info, problem: 'missing_param'}
  if (binSize == null || binSize < MIN_BIN_BYTES) return {...info, problem: 'missing_bin'}
  if (scale == null) return {...info, problem: 'scale'}
  const problem = await readParamProblem(path.join(dir, `${id}.param`))
  return problem ? {...info, problem} : {...info, valid: true}
}

export async function listCustomUpscaleModels(db: ApiDb): Promise<CustomUpscaleModelInfo[]> {
  const dir = getCustomUpscaleModelsDir(db)
  let names: string[]
  try {
    names = await fs.promises.readdir(dir)
  } catch {
    return []
  }
  const ids = new Set<string>()
  for (const name of names) {
    if (name.startsWith('.')) continue
    const parts = splitCustomUpscaleFileName(name)
    if (parts && parts.extension !== '.zip') ids.add(parts.id)
  }
  const models = await Promise.all([...ids].map((id) => describeModel(dir, id)))
  return models.sort((a, b) => a.id.localeCompare(b.id, undefined, {sensitivity: 'base'}))
}

/** A usable model for a run; the error names what is wrong so the user can fix the folder. */
export async function resolveCustomUpscaleModel(db: ApiDb, id: string): Promise<{model: string; modelScale: number; modelsDir: string}> {
  if (!isCustomUpscaleModelId(id)) throw new Error('Invalid custom model name')
  const dir = getCustomUpscaleModelsDir(db)
  const info = await describeModel(dir, id)
  if (!info.valid) throw new Error(`Custom model ${id} cannot be used (${info.problem})`)
  return {model: id, modelScale: info.scale, modelsDir: dir}
}

function sizeLimit(max: number) {
  let bytes = 0
  return new Transform({transform(chunk, _encoding, callback) {
    bytes += chunk.length
    callback(bytes > max ? new Error('Model file is too large') : null, chunk)
  }})
}

async function validateStaged(file: string, extension: string) {
  if (extension === '.param') {
    const problem = await readParamProblem(file)
    if (problem === 'format') throw new Error('Not an ncnn .param file')
    if (problem === 'blobs') throw new Error('This ncnn model has no "data" input or "output" blob, so Real-ESRGAN cannot run it')
  } else if ((fileSize(file) ?? 0) < MIN_BIN_BYTES) {
    throw new Error('The .bin file is empty or incomplete')
  }
}

type StagedFile = {staged: string; destination: string}

async function commit(files: StagedFile[]) {
  for (const file of files) {
    if (fs.existsSync(file.destination)) throw new Error(`${path.basename(file.destination)} already exists. Delete the model first to replace it.`)
  }
  for (const file of files) await fs.promises.rename(file.staged, file.destination)
}

async function stageZip(archivePath: string, dir: string, staging: string): Promise<StagedFile[]> {
  const archive = new StreamZip.async({file: archivePath})
  try {
    const entries = await archive.entries()
    const files: StagedFile[] = []
    for (const entry of Object.values(entries)) {
      if (entry.isDirectory) continue
      const base = path.posix.basename(String(entry.name).replace(/\\/g, '/'))
      const parts = splitCustomUpscaleFileName(base)
      if (!parts || parts.extension === '.zip' || base.startsWith('.')) continue
      if (!isCustomUpscaleModelId(parts.id)) throw new Error(`Unsupported model file name in ZIP: ${base}`)
      if (entry.size > CUSTOM_UPSCALE_UPLOAD_MAX_BYTES) throw new Error('Model file is too large')
      const staged = path.join(staging, base)
      if (files.some((file) => file.staged === staged)) throw new Error(`ZIP contains ${base} more than once`)
      await pipeline(await archive.stream(entry.name), sizeLimit(CUSTOM_UPSCALE_UPLOAD_MAX_BYTES), fs.createWriteStream(staged))
      await validateStaged(staged, parts.extension)
      files.push({staged, destination: path.join(dir, base)})
    }
    if (!files.length) throw new Error('ZIP contains no .param or .bin files')
    return files
  } finally {
    await archive.close().catch(() => undefined)
  }
}

let importing = false

/** Streams one uploaded `.param`, `.bin` or `.zip` into the custom models folder; returns the model ids it touched. */
export async function importCustomUpscaleModelFile(db: ApiDb, fileName: string, body: Readable): Promise<string[]> {
  const parts = splitCustomUpscaleFileName(path.basename(fileName))
  if (!parts) throw new Error('Expected a .param, .bin or .zip file')
  if (parts.extension !== '.zip' && !isCustomUpscaleModelId(parts.id)) throw new Error('Unsupported model file name')
  if (importing) throw new Error('A model import is already in progress')
  importing = true
  const dir = ensureCustomUpscaleModelsDir(db)
  const staging = path.join(dir, `.import-${randomUUID()}`)
  try {
    await fs.promises.mkdir(staging)
    const upload = path.join(staging, `.upload${parts.extension}`)
    await pipeline(body, sizeLimit(CUSTOM_UPSCALE_UPLOAD_MAX_BYTES), fs.createWriteStream(upload))
    let files: StagedFile[]
    if (parts.extension === '.zip') {
      files = await stageZip(upload, dir, staging)
    } else {
      await validateStaged(upload, parts.extension)
      files = [{staged: upload, destination: path.join(dir, `${parts.id}${parts.extension}`)}]
    }
    await commit(files)
    return [...new Set(files.map((file) => splitCustomUpscaleFileName(path.basename(file.destination))!.id))]
  } finally {
    importing = false
    await fs.promises.rm(staging, {recursive: true, force: true}).catch(() => undefined)
  }
}

/** Removes both files of a model; only names inside the custom folder are accepted. */
export async function deleteCustomUpscaleModel(db: ApiDb, id: string): Promise<boolean> {
  if (!isCustomUpscaleModelId(id)) throw new Error('Invalid custom model name')
  const dir = getCustomUpscaleModelsDir(db)
  let removed = false
  for (const extension of ['.param', '.bin']) {
    const file = path.join(dir, `${id}${extension}`)
    if (path.dirname(file) !== dir || fileSize(file) == null) continue
    await fs.promises.rm(file, {force: true})
    removed = true
  }
  return removed
}
