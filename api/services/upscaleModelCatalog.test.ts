import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import type {ApiDb} from '../types/db'
import {findUpscaleCatalogModel} from '../../shared/upscaleModelCatalog'
import {
  deleteUpscaleCatalogModel,
  ensureUpscaleCatalogModel,
  getUpscaleCatalogDir,
  isUpscaleCatalogModelInstalled,
  listUpscaleCatalogStatus,
} from './upscaleModelCatalog'

const model = findUpscaleCatalogModel('general_v3')!

let root: string
let db: ApiDb
let dir: string

beforeEach(() => {
  root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-upscale-catalog-'))
  db = {path_databases: root} as unknown as ApiDb
  dir = getUpscaleCatalogDir(db)
})
afterEach(() => {
  fs.rmSync(root, {recursive: true, force: true})
})

function install(binBytes = model.binBytes) {
  fs.mkdirSync(dir, {recursive: true})
  fs.writeFileSync(path.join(dir, `${model.file}.param`), '7767517\n')
  fs.closeSync(fs.openSync(path.join(dir, `${model.file}.bin`), 'w'))
  fs.truncateSync(path.join(dir, `${model.file}.bin`), binBytes)
}

describe('upscale model catalog storage', () => {
  it('keeps models in a folder whose path contains "models"', () => {
    expect(dir.split(path.sep)).toContain('models')
  })

  it('treats a model as installed only when the .bin has the exact size', () => {
    expect(isUpscaleCatalogModelInstalled(db, model)).toBe(false)
    install(model.binBytes - 1)
    expect(isUpscaleCatalogModelInstalled(db, model)).toBe(false)
    install()
    expect(isUpscaleCatalogModelInstalled(db, model)).toBe(true)
  })

  it('lists every catalog model with its install state', () => {
    install()
    const status = listUpscaleCatalogStatus(db)
    expect(status.find((entry) => entry.key === 'general_v3')).toEqual({key: 'general_v3', installed: true})
    expect(status.find((entry) => entry.key === 'hfa2k')).toEqual({key: 'hfa2k', installed: false})
  })

  it('returns an installed model without downloading', async () => {
    install()
    await expect(ensureUpscaleCatalogModel(db, 'general_v3')).resolves.toEqual({model: model.file, modelScale: 4, modelsDir: dir})
  })

  it('rejects unknown keys', async () => {
    await expect(ensureUpscaleCatalogModel(db, '../evil')).rejects.toThrow('Unknown upscale model')
    await expect(deleteUpscaleCatalogModel(db, '../evil')).rejects.toThrow('Unknown upscale model')
  })

  it('deletes only the files of the chosen model', async () => {
    install()
    fs.writeFileSync(path.join(dir, 'other.param'), 'x')
    await deleteUpscaleCatalogModel(db, 'general_v3')
    expect(fs.readdirSync(dir)).toEqual(['other.param'])
  })
})
