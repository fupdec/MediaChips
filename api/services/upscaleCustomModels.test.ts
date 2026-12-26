import fs from 'fs'
import os from 'os'
import path from 'path'
import {Readable} from 'stream'
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import type {ApiDb} from '../types/db'
import {
  deleteCustomUpscaleModel,
  getCustomUpscaleModelsDir,
  importCustomUpscaleModelFile,
  listCustomUpscaleModels,
  resolveCustomUpscaleModel,
} from './upscaleCustomModels'

const PARAM = '7767517\n3 3\nInput input.1 0 1 data\nConvolution Conv_0 1 1 data 703 0=64\nConvolution Conv_1 1 1 703 output 0=3\n'
const BIN = Buffer.alloc(128 * 1024, 1)

let root: string
let db: ApiDb
let dir: string

beforeEach(() => {
  root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-upscale-models-'))
  db = {path_databases: root} as unknown as ApiDb
  dir = getCustomUpscaleModelsDir(db)
})
afterEach(() => {
  fs.rmSync(root, {recursive: true, force: true})
})

function drop(name: string, content: string | Buffer) {
  fs.mkdirSync(dir, {recursive: true})
  fs.writeFileSync(path.join(dir, name), content)
}

describe('listCustomUpscaleModels', () => {
  it('returns nothing before the folder exists', async () => {
    expect(await listCustomUpscaleModels(db)).toEqual([])
  })

  it('picks up pairs copied into the folder by hand and explains broken ones', async () => {
    drop('4x-Good.param', PARAM)
    drop('4x-Good.bin', BIN)
    drop('2x-OnlyParam.param', PARAM)
    drop('Incompatible.param', PARAM.replace('output', 'out0'))
    drop('Incompatible.bin', BIN)
    drop('8x-Huge.param', PARAM)
    drop('8x-Huge.bin', BIN)
    drop('readme.txt', 'ignored')
    drop('.import-temp.bin', BIN)
    const models = await listCustomUpscaleModels(db)
    expect(models.map((model) => [model.id, model.valid, model.problem ?? null])).toEqual([
      ['2x-OnlyParam', false, 'missing_bin'],
      ['4x-Good', true, null],
      ['8x-Huge', false, 'scale'],
      ['Incompatible', false, 'blobs'],
    ])
    expect(models.find((model) => model.id === '2x-OnlyParam')?.scale).toBe(2)
  })
})

describe('resolveCustomUpscaleModel', () => {
  it('returns the folder and native scale of a complete model', async () => {
    drop('RealESRGAN_x2.param', PARAM)
    drop('RealESRGAN_x2.bin', BIN)
    expect(await resolveCustomUpscaleModel(db, 'RealESRGAN_x2')).toEqual({model: 'RealESRGAN_x2', modelScale: 2, modelsDir: dir})
  })

  it('refuses missing models and path-like names', async () => {
    await expect(resolveCustomUpscaleModel(db, 'Missing')).rejects.toThrow('missing_param')
    await expect(resolveCustomUpscaleModel(db, '../x')).rejects.toThrow('Invalid custom model name')
  })
})

describe('importCustomUpscaleModelFile', () => {
  it('stores uploaded files and never overwrites an existing one', async () => {
    expect(await importCustomUpscaleModelFile(db, '4x-New.bin', Readable.from([BIN]))).toEqual(['4x-New'])
    expect(await importCustomUpscaleModelFile(db, '4x-New.param', Readable.from([PARAM]))).toEqual(['4x-New'])
    expect((await listCustomUpscaleModels(db)).map((model) => model.valid)).toEqual([true])
    await expect(importCustomUpscaleModelFile(db, '4x-New.param', Readable.from([PARAM]))).rejects.toThrow('already exists')
    expect(fs.readdirSync(dir).sort()).toEqual(['4x-New.bin', '4x-New.param'])
  })

  it('rejects files that are not ncnn models', async () => {
    await expect(importCustomUpscaleModelFile(db, 'model.pth', Readable.from(['x']))).rejects.toThrow('.param, .bin or .zip')
    await expect(importCustomUpscaleModelFile(db, 'Bad.param', Readable.from(['{"json": true}']))).rejects.toThrow('Not an ncnn')
    await expect(importCustomUpscaleModelFile(db, 'Tiny.bin', Readable.from([Buffer.alloc(10)]))).rejects.toThrow('incomplete')
    expect(fs.readdirSync(dir)).toEqual([])
  })
})

describe('deleteCustomUpscaleModel', () => {
  it('removes both files of a model only', async () => {
    drop('A.param', PARAM)
    drop('A.bin', BIN)
    drop('B.param', PARAM)
    expect(await deleteCustomUpscaleModel(db, 'A')).toBe(true)
    expect(fs.readdirSync(dir)).toEqual(['B.param'])
    expect(await deleteCustomUpscaleModel(db, 'A')).toBe(false)
    await expect(deleteCustomUpscaleModel(db, '../B')).rejects.toThrow('Invalid')
  })
})
