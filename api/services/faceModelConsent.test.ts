/** @vitest-environment node */
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, describe, expect, it} from 'vitest'
import type {ApiDb} from '../types/db'
import {hasDownloadedModel, prepareDetectModel} from './faceDetector'
import {ensureCachedModelFile, getFaceModelCacheDir} from './faceOrtRuntime'

const roots: string[] = []

afterEach(() => {
  for (const root of roots.splice(0)) fs.rmSync(root, {recursive: true, force: true})
})

function makeDb(): ApiDb {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'face-consent-'))
  roots.push(root)
  return {path_databases: root} as ApiDb
}

describe('face model consent', () => {
  it('prepareDetectModel refuses to download without an explicit download request', async () => {
    const db = makeDb()
    await expect(prepareDetectModel(db).next()).rejects.toThrow(/Face detection model is not downloaded/)
    expect(fs.existsSync(path.join(getFaceModelCacheDir(db, 'scrfd-10g'), 'det_10g.onnx'))).toBe(false)
  })

  it('treats a manually installed detection file as ready without downloading', async () => {
    const db = makeDb()
    const dir = getFaceModelCacheDir(db, 'scrfd-10g')
    fs.mkdirSync(dir, {recursive: true})
    const filePath = path.join(dir, 'det_10g.onnx')
    fs.writeFileSync(filePath, 'cached-detect')

    expect(hasDownloadedModel(db)).toBe(true)
    await expect(ensureCachedModelFile(db, {
      modelId: 'scrfd-10g',
      filename: 'det_10g.onnx',
      url: 'http://127.0.0.1:9/unreachable.onnx',
      errorLabel: 'face model',
    })).resolves.toEqual({path: filePath, downloaded: false})
  })
})
