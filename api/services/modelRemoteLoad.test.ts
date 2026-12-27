/** @vitest-environment node */
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {CLIP_REQUIRED_FILES} from '../../shared/manualModels'
import type {ApiDb} from '../types/db'

const xenovaEnv = {
  cacheDir: '',
  localModelPath: '',
  allowRemoteModels: true,
  allowLocalModels: false,
}

const fromPretrained = vi.fn(async () => ({}))
const pipeline = vi.fn(async () => {
  const classifier = async () => []
  return Object.assign(classifier, {data: new Float32Array([1])})
})

const isolatedModelsRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'no-project-models-'))

vi.mock('../../shared/projectRoot', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../shared/projectRoot')>()
  return {
    ...actual,
    projectPath: (...parts: string[]) => (
      parts[0] === 'models' ? path.join(isolatedModelsRoot, ...parts) : actual.projectPath(...parts)
    ),
  }
})

vi.mock('./xenovaRuntime', () => ({
  requireXenovaTransformers: () => ({
    env: xenovaEnv,
    pipeline,
    AutoTokenizer: {from_pretrained: fromPretrained},
    CLIPTextModelWithProjection: {from_pretrained: fromPretrained},
    AutoProcessor: {from_pretrained: fromPretrained},
    CLIPVisionModelWithProjection: {from_pretrained: fromPretrained},
    RawImage: {read: vi.fn()},
  }),
}))

const roots: string[] = [isolatedModelsRoot]

function makeDb(): ApiDb {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'model-remote-'))
  roots.push(root)
  return {path_databases: root} as ApiDb
}

function writeClipFiles(modelsRoot: string) {
  const directory = path.join(modelsRoot, 'Xenova/clip-vit-base-patch32')
  for (const file of CLIP_REQUIRED_FILES) {
    const target = path.join(directory, file)
    fs.mkdirSync(path.dirname(target), {recursive: true})
    fs.writeFileSync(target, 'contents')
  }
}

function writeParserFiles(modelsRoot: string) {
  const directory = path.join(modelsRoot, 'Xenova/all-MiniLM-L6-v2')
  fs.mkdirSync(directory, {recursive: true})
  fs.writeFileSync(path.join(directory, 'config.json'), '{}')
}

function writeOpusFiles(modelsRoot: string, token: string) {
  const directory = path.join(modelsRoot, 'Xenova', token)
  fs.mkdirSync(directory, {recursive: true})
  fs.writeFileSync(path.join(directory, 'config.json'), '{}')
}

beforeEach(() => {
  xenovaEnv.allowRemoteModels = true
  xenovaEnv.allowLocalModels = false
  fromPretrained.mockClear()
  pipeline.mockClear()
  vi.resetModules()
})

afterEach(() => {
  for (const root of roots.splice(0)) {
    if (root === isolatedModelsRoot) continue
    fs.rmSync(root, {recursive: true, force: true})
  }
})

describe('CLIP embedding load consent', () => {
  it('refuses to download when files are missing and remote load is not allowed', async () => {
    const {loadClipEmbeddingRuntime, getClipEmbeddingStatus} = await import('./clipEmbeddingModel')
    const db = makeDb()
    await expect(loadClipEmbeddingRuntime(db)).rejects.toThrow(/CLIP model is not downloaded/)
    expect(fromPretrained).not.toHaveBeenCalled()
    expect(getClipEmbeddingStatus(db).status).toBe('error')
    expect(getClipEmbeddingStatus(db).message).toMatch(/not downloaded/)
  })

  it('starts from files already in the models folder without enabling remote download', async () => {
    const {loadClipEmbeddingRuntime} = await import('./clipEmbeddingModel')
    const db = makeDb()
    writeClipFiles(path.join(db.path_databases!, 'models'))
    await loadClipEmbeddingRuntime(db)
    expect(fromPretrained).toHaveBeenCalled()
    expect(xenovaEnv.allowRemoteModels).toBe(false)
    expect(xenovaEnv.allowLocalModels).toBe(true)
  })
})

describe('CLIP tagger load consent', () => {
  it('refuses to download when files are missing', async () => {
    const {loadModel} = await import('./videoClipTagger')
    const db = makeDb()
    await expect(loadModel(db)).rejects.toThrow(/CLIP model is not downloaded/)
    expect(pipeline).not.toHaveBeenCalled()
  })

  it('starts from files already in the models folder', async () => {
    const {loadModel, prepareClipModel} = await import('./videoClipTagger')
    const db = makeDb()
    writeClipFiles(path.join(db.path_databases!, 'models'))
    await loadModel(db)
    expect(pipeline).toHaveBeenCalled()
    expect(xenovaEnv.allowRemoteModels).toBe(false)

    const events = []
    for await (const event of prepareClipModel(db)) events.push(event)
    expect(events).toEqual([])
  })

  it('lets the explicit CLIP download path opt in to a remote fetch', async () => {
    const {prepareClipModel} = await import('./videoClipTagger')
    const db = makeDb()
    for await (const _event of prepareClipModel(db)) {
      // mocked pipeline; no real download
    }
    expect(pipeline).toHaveBeenCalled()
    expect(xenovaEnv.allowRemoteModels).toBe(true)
  })
})

describe('parser embedding load consent', () => {
  it('refuses to download when the MiniLM files are missing', async () => {
    const {loadModel, getStatus} = await import('./embeddingModel')
    const db = makeDb()
    await expect(loadModel(db)).rejects.toThrow(/Parser model is not downloaded/)
    expect(pipeline).not.toHaveBeenCalled()
    expect(getStatus(db, true).status).toBe('error')
  })

  it('starts from files already in the models folder', async () => {
    const {loadModel} = await import('./embeddingModel')
    const db = makeDb()
    writeParserFiles(path.join(db.path_databases!, 'models'))
    await loadModel(db)
    expect(pipeline).toHaveBeenCalled()
    expect(xenovaEnv.allowRemoteModels).toBe(false)
  })

  it('allows remote download only when the download endpoint opts in', async () => {
    const {loadModel} = await import('./embeddingModel')
    const db = makeDb()
    await loadModel(db, {allowRemote: true})
    expect(pipeline).toHaveBeenCalled()
    expect(xenovaEnv.allowRemoteModels).toBe(true)
  })
})

describe('Opus translation load consent', () => {
  it('refuses to download and prefetch stays idle when files are missing', async () => {
    const {loadOpusMtRuntime, prefetchOpusMtModel} = await import('./opusMtTranslate')
    const db = makeDb()
    prefetchOpusMtModel(db, 'ru')
    await expect(loadOpusMtRuntime(db, 'ru')).rejects.toThrow(/Translation model .* is not downloaded/)
    expect(pipeline).not.toHaveBeenCalled()
  })

  it('starts from files already in the models folder', async () => {
    const {loadOpusMtRuntime} = await import('./opusMtTranslate')
    const db = makeDb()
    writeOpusFiles(path.join(db.path_databases!, 'models'), 'opus-mt-ru-en')
    await loadOpusMtRuntime(db, 'ru')
    expect(pipeline).toHaveBeenCalled()
    expect(xenovaEnv.allowRemoteModels).toBe(false)
  })
})
