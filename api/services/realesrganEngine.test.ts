// @vitest-environment node
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import type {ApiDb} from '../types/db'
import {getRealesrganZipBytes} from './realesrganDownload'

const mocks = vi.hoisted(() => ({downloadFile: vi.fn(), extractZip: vi.fn()}))
vi.mock('./tagImageAiUpscale', async (original) => ({...await original<object>(), ...mocks}))
import {ensureRealesrganEngine, findInstalledRealesrganEngine} from './realesrganEngine'

let dir: string, db: ApiDb
const binary = process.platform === 'win32' ? 'realesrgan-ncnn-vulkan.exe' : 'realesrgan-ncnn-vulkan'

/** Sparse file: the right size without writing 50 MB. */
function writeZip(file: string, bytes = getRealesrganZipBytes()) {
  fs.mkdirSync(path.dirname(file), {recursive: true})
  fs.writeFileSync(file, '')
  fs.truncateSync(file, bytes)
}

/** A download that ends when the test says so, or when it is aborted. */
function heldDownload() {
  let finish = () => {}
  mocks.downloadFile.mockImplementationOnce((_url: string, file: string, _progress: unknown, signal: AbortSignal) => new Promise<void>((resolve, reject) => {
    finish = () => { writeZip(file); resolve() }
    signal.addEventListener('abort', () => reject(new Error('aborted')))
  }))
  return {finish: () => finish()}
}

beforeEach(() => {
  dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-engine-'))
  db = {path_databases: dir} as ApiDb
  mocks.downloadFile.mockReset().mockImplementation(async (_url: string, file: string) => writeZip(file))
  mocks.extractZip.mockReset().mockImplementation(async (_zip: string, dest: string) => {
    fs.mkdirSync(path.join(dest, 'models'), {recursive: true})
    fs.writeFileSync(path.join(dest, binary), '')
  })
})
afterEach(() => fs.rmSync(dir, {recursive: true, force: true}))

describe('ensureRealesrganEngine', () => {
  it('keeps a shared download running when only one of the jobs is cancelled', async () => {
    const download = heldDownload()
    const first = new AbortController()
    const cancelled = ensureRealesrganEngine(db, {signal: first.signal})
    const other = ensureRealesrganEngine(db, {signal: new AbortController().signal})
    await vi.waitFor(() => expect(mocks.downloadFile).toHaveBeenCalledTimes(1))
    first.abort()
    await expect(cancelled).rejects.toThrow('Upscale cancelled')
    download.finish()
    await expect(other).resolves.toMatchObject({modelsDir: expect.any(String)})
    expect(mocks.downloadFile).toHaveBeenCalledTimes(1)
  })

  it('stops the download when nobody waits for it and starts again on the next run', async () => {
    heldDownload()
    const controller = new AbortController()
    const run = ensureRealesrganEngine(db, {signal: controller.signal})
    await vi.waitFor(() => expect(mocks.downloadFile).toHaveBeenCalledTimes(1))
    const downloadSignal = mocks.downloadFile.mock.calls[0][3] as AbortSignal
    controller.abort()
    await expect(run).rejects.toThrow('Upscale cancelled')
    expect(downloadSignal.aborted).toBe(true)
    await expect(ensureRealesrganEngine(db)).resolves.toBeTruthy()
    expect(mocks.downloadFile).toHaveBeenCalledTimes(2)
  })

  it('refuses a package of the wrong size', async () => {
    mocks.downloadFile.mockImplementationOnce(async (_url: string, file: string) => writeZip(file, 30 * 1024 * 1024))
    await expect(ensureRealesrganEngine(db)).rejects.toThrow('unexpected size')
    expect(mocks.extractZip).not.toHaveBeenCalled()
    expect(await findInstalledRealesrganEngine(db)).toBeNull()
  })

  it('downloads a damaged package again instead of failing on it forever', async () => {
    mocks.extractZip.mockRejectedValueOnce(new Error('Bad archive'))
    await expect(ensureRealesrganEngine(db)).rejects.toThrow('Bad archive')
    await expect(ensureRealesrganEngine(db)).resolves.toBeTruthy()
    expect(mocks.downloadFile).toHaveBeenCalledTimes(2)
  })
})
