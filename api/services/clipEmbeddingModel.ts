import {CLIP_REQUIRED_FILES} from '../../shared/manualModels'
import type {ApiDb} from '../types/db'
import type {ModelStatus} from '../types/mlModels'
import {projectPath} from '../../shared/projectRoot'
import {resolveProcessResourcesPath} from '../utils/resourcesPath'
import {
  getGridTileCropBoxes,
  l2Normalize,
  type ClipEmbeddingVector,
} from './clipEmbeddingMath'
import {VIDEO_GRID_SPRITE} from '../../shared/videoPreview'
import {applyXenovaModelEnv, missingLocalModelError} from './missingLocalModel'
import {requireXenovaTransformers} from './xenovaRuntime'
import fs from 'fs'
import path from 'path'

export const CLIP_EMBEDDING_MODEL = 'Xenova/clip-vit-base-patch32'
/** DB index key — bump suffix when packing/format changes so backfill reindexes. */
export const CLIP_EMBEDDING_INDEX_KEY = `${CLIP_EMBEDDING_MODEL}#tiles-v1`

type ClipTokenizer = {
  (texts: string[], options?: Record<string, unknown>): Record<string, unknown>
}

type ClipProcessor = {
  (image: unknown): Promise<Record<string, unknown>> | Record<string, unknown>
}

type ClipTextModel = {
  (inputs: Record<string, unknown>): Promise<{text_embeds: {data: ArrayLike<number>; dims: number[]}}>
}

type ClipVisionModel = {
  (inputs: Record<string, unknown>): Promise<{image_embeds: {data: ArrayLike<number>; dims: number[]}}>
}

type ClipRawImage = {
  width: number
  height: number
  crop: (box: [number, number, number, number]) => Promise<ClipRawImage>
}

type ClipRuntime = {
  tokenizer: ClipTokenizer
  textModel: ClipTextModel
  processor: ClipProcessor
  visionModel: ClipVisionModel
  RawImage: {read: (filePath: string) => Promise<ClipRawImage>}
}

let runtime: ClipRuntime | null = null
let loadingPromise: Promise<ClipRuntime> | null = null
let lastError: Error | null = null

function getWritableModelCacheDir(db: ApiDb) {
  const base = db?.path_databases || process.app_folder || projectPath('app_storage')
  return path.join(base, 'models')
}

function getBundledModelsDir() {
  const resourcesPath = resolveProcessResourcesPath()
  if (resourcesPath) {
    const bundled = path.join(resourcesPath, 'models')
    if (fs.existsSync(bundled)) return bundled
  }

  const projectModels = projectPath('models')
  if (fs.existsSync(projectModels)) return projectModels

  return null
}

function getModelCacheDir(db: ApiDb) {
  return getWritableModelCacheDir(db)
}

function clipFilesPresent(root: string) {
  return CLIP_REQUIRED_FILES.every(file => {
    const target = path.join(root, CLIP_EMBEDDING_MODEL, file)
    return fs.existsSync(target) && fs.statSync(target).size > 0
  })
}

function hasDownloadedClipModel(db: ApiDb) {
  return clipFilesPresent(getModelCacheDir(db))
}

function resolveLocalClipModelRoot(db: ApiDb): string | null {
  const cacheDir = getWritableModelCacheDir(db)
  if (clipFilesPresent(cacheDir)) return cacheDir
  const bundledDir = getBundledModelsDir()
  if (bundledDir && clipFilesPresent(bundledDir)) return bundledDir
  return null
}

async function loadClipEmbeddingRuntime(
  db: ApiDb,
  options: {allowRemote?: boolean} = {},
): Promise<ClipRuntime> {
  if (runtime) return runtime
  if (loadingPromise) return loadingPromise

  loadingPromise = (async () => {
    try {
      const cacheDir = getWritableModelCacheDir(db)
      const localRoot = resolveLocalClipModelRoot(db)
      const allowRemote = Boolean(options.allowRemote)
      if (!localRoot && !allowRemote) {
        throw missingLocalModelError('CLIP model')
      }
      fs.mkdirSync(cacheDir, {recursive: true})

      const {
        AutoTokenizer,
        CLIPTextModelWithProjection,
        AutoProcessor,
        CLIPVisionModelWithProjection,
        RawImage,
        env,
      } = requireXenovaTransformers()

      applyXenovaModelEnv(env, {
        cacheDir,
        localModelPath: localRoot || cacheDir,
        allowRemote,
      })

      const [tokenizer, textModel, processor, visionModel] = await Promise.all([
        AutoTokenizer.from_pretrained(CLIP_EMBEDDING_MODEL),
        CLIPTextModelWithProjection.from_pretrained(CLIP_EMBEDDING_MODEL, {quantized: true}),
        AutoProcessor.from_pretrained(CLIP_EMBEDDING_MODEL),
        CLIPVisionModelWithProjection.from_pretrained(CLIP_EMBEDDING_MODEL, {quantized: true}),
      ])

      runtime = {
        tokenizer,
        textModel,
        processor,
        visionModel,
        RawImage,
      }
      lastError = null
      return runtime
    } catch (error: unknown) {
      lastError = error instanceof Error ? error : new Error(String(error))
      throw lastError
    }
  })().finally(() => {
    loadingPromise = null
  })

  return loadingPromise
}

function tensorToVector(data: ArrayLike<number>, dims: number[]): ClipEmbeddingVector {
  const flat = Array.from(data)
  if (dims.length === 2 && dims[0] === 1) {
    return l2Normalize(flat.slice(0, dims[1]))
  }
  return l2Normalize(flat)
}

async function embedClipText(db: ApiDb, text: string): Promise<ClipEmbeddingVector> {
  const vectors = await embedClipTexts(db, [text])
  return vectors[0] || []
}

/** Batch-encode CLIP text strings (empty strings yield empty vectors). */
async function embedClipTexts(db: ApiDb, texts: string[]): Promise<ClipEmbeddingVector[]> {
  if (!texts.length) return []
  const model = await loadClipEmbeddingRuntime(db)
  const normalized = texts.map((text) => String(text || '').trim())
  const nonEmptyIndexes: number[] = []
  const nonEmptyTexts: string[] = []
  for (let index = 0; index < normalized.length; index++) {
    if (!normalized[index]) continue
    nonEmptyIndexes.push(index)
    nonEmptyTexts.push(normalized[index])
  }

  const out: ClipEmbeddingVector[] = texts.map(() => [])
  if (!nonEmptyTexts.length) return out

  // Keep batches modest — tokenizer padding grows with the longest string.
  const batchSize = 32
  for (let offset = 0; offset < nonEmptyTexts.length; offset += batchSize) {
    const batchTexts = nonEmptyTexts.slice(offset, offset + batchSize)
    const batchIndexes = nonEmptyIndexes.slice(offset, offset + batchSize)
    const inputs = model.tokenizer(batchTexts, {padding: true, truncation: true})
    const {text_embeds} = await model.textModel(inputs)
    const dims = text_embeds.dims || []
    const data = Array.from(text_embeds.data)
    if (dims.length === 2) {
      const width = dims[1]
      for (let row = 0; row < batchTexts.length; row++) {
        const start = row * width
        out[batchIndexes[row]] = tensorToVector(data.slice(start, start + width), [1, width])
      }
    } else if (batchTexts.length === 1) {
      out[batchIndexes[0]] = tensorToVector(text_embeds.data, text_embeds.dims)
    }
  }

  return out
}

async function embedClipRawImage(db: ApiDb, image: ClipRawImage): Promise<ClipEmbeddingVector> {
  const model = await loadClipEmbeddingRuntime(db)
  const inputs = await model.processor(image)
  const {image_embeds} = await model.visionModel(inputs)
  return tensorToVector(image_embeds.data, image_embeds.dims)
}

async function embedClipImageFile(db: ApiDb, imagePath: string): Promise<ClipEmbeddingVector> {
  const filePath = String(imagePath || '')
  if (!filePath || !fs.existsSync(filePath)) {
    throw new Error(`CLIP image not found: ${filePath}`)
  }

  const model = await loadClipEmbeddingRuntime(db)
  const image = await model.RawImage.read(filePath)
  return embedClipRawImage(db, image)
}

/**
 * Embed a contact-sheet as one vector per tile (max-pooled at search time).
 * Falls back to a single whole-image embedding if the sheet cannot be split.
 */
async function embedClipImageTiles(
  db: ApiDb,
  imagePath: string,
  cols = VIDEO_GRID_SPRITE.cols,
  rows = VIDEO_GRID_SPRITE.rows,
): Promise<ClipEmbeddingVector[]> {
  const filePath = String(imagePath || '')
  if (!filePath || !fs.existsSync(filePath)) {
    throw new Error(`CLIP image not found: ${filePath}`)
  }

  const model = await loadClipEmbeddingRuntime(db)
  const image = await model.RawImage.read(filePath)
  const boxes = getGridTileCropBoxes(image.width, image.height, cols, rows)
  if (!boxes.length) {
    const whole = await embedClipRawImage(db, image)
    return whole.length ? [whole] : []
  }

  const tiles: ClipEmbeddingVector[] = []
  for (const box of boxes) {
    const cropped = await image.crop(box)
    const embedding = await embedClipRawImage(db, cropped)
    if (embedding.length) tiles.push(embedding)
  }

  if (tiles.length) return tiles

  const whole = await embedClipRawImage(db, image)
  return whole.length ? [whole] : []
}

function getClipEmbeddingStatus(db: ApiDb, enabled = true): ModelStatus {
  if (!enabled) return {status: 'disabled', model: CLIP_EMBEDDING_MODEL}
  if (runtime) return {status: 'loaded', model: CLIP_EMBEDDING_MODEL, path: getModelCacheDir(db)}
  if (loadingPromise) return {status: 'loading', model: CLIP_EMBEDDING_MODEL, path: getModelCacheDir(db)}
  if (lastError && !hasDownloadedClipModel(db)) {
    return {
      status: 'error',
      model: CLIP_EMBEDDING_MODEL,
      path: getModelCacheDir(db),
      message: lastError.message,
    }
  }
  return {
    status: hasDownloadedClipModel(db) ? 'downloaded' : 'not_downloaded',
    model: CLIP_EMBEDDING_MODEL,
    path: getModelCacheDir(db),
  }
}

export {
  embedClipImageFile,
  embedClipImageTiles,
  embedClipText,
  embedClipTexts,
  getClipEmbeddingStatus,
  getModelCacheDir,
  hasDownloadedClipModel,
  loadClipEmbeddingRuntime,
}

export function clearModelImportError() { lastError = null }

export function isModelImportBusy() { return Boolean(runtime || loadingPromise) }
