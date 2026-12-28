// @vitest-environment node
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import type {ApiDb} from '../types/db'
import {
  LEGACY_LANGUAGE_MODEL_DIR,
  LEGACY_LANGUAGE_MODEL_FILE,
  removeLegacyLanguageModel,
  scheduleLegacyLanguageModelCleanup,
} from './legacyLanguageModelCleanup'

let storage: string
let root: string
let dir: string

beforeEach(() => {
  storage = fs.mkdtempSync(path.join(os.tmpdir(), 'legacy-language-model-'))
  root = path.join(storage, 'models')
  dir = path.join(root, LEGACY_LANGUAGE_MODEL_DIR)
  fs.mkdirSync(path.join(root, 'Xenova'), {recursive: true})
  fs.writeFileSync(path.join(root, 'Xenova', 'model.onnx'), 'keep')
})

afterEach(() => fs.rmSync(storage, {recursive: true, force: true}))

function writeModel(target = dir) {
  fs.mkdirSync(target, {recursive: true})
  fs.writeFileSync(path.join(target, LEGACY_LANGUAGE_MODEL_FILE), 'model')
}

it('removes the model, its interrupted download and the folder, keeping other models', async () => {
  writeModel()
  fs.writeFileSync(path.join(dir, `${LEGACY_LANGUAGE_MODEL_FILE}.download`), 'part')
  expect(await removeLegacyLanguageModel(root)).toBe(9)
  expect(fs.readdirSync(root)).toEqual(['Xenova'])
  expect(fs.existsSync(path.join(root, 'Xenova', 'model.onnx'))).toBe(true)
  expect(await removeLegacyLanguageModel(root)).toBe(0)
})

it('does nothing when the models folder does not exist', async () => {
  expect(await removeLegacyLanguageModel(path.join(storage, 'missing'))).toBe(0)
})

it('keeps files the app did not write', async () => {
  writeModel()
  fs.writeFileSync(path.join(dir, 'other.gguf'), 'user')
  await removeLegacyLanguageModel(root)
  expect(fs.readdirSync(dir)).toEqual(['other.gguf'])
})

it.skipIf(process.platform === 'win32')('does not follow a linked folder', async () => {
  const outside = path.join(storage, 'outside')
  writeModel(outside)
  fs.symlinkSync(outside, dir)
  expect(await removeLegacyLanguageModel(root)).toBe(0)
  expect(fs.readdirSync(outside)).toEqual([LEGACY_LANGUAGE_MODEL_FILE])
})

it('cleans the storage shared by all libraries after startup', async () => {
  writeModel()
  const log = vi.spyOn(console, 'log').mockImplementation(() => {})
  try {
    scheduleLegacyLanguageModelCleanup({path_databases: storage} as ApiDb, 0)
    await vi.waitFor(() => expect(fs.existsSync(dir)).toBe(false))
  } finally {
    log.mockRestore()
  }
})
