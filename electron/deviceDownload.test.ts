/**
 * @vitest-environment node
 */
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {downloadErrorCode, downloadToFile, parseDownloadUrl, safeFileName} from './deviceDownload'

vi.mock('electron', () => ({app: {}, BrowserWindow: {}, dialog: {}, ipcMain: {}, net: {}}))

let dir: string
beforeEach(() => { dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-device-download-')) })
afterEach(() => { fs.rmSync(dir, {recursive: true, force: true}) })

function run(response: () => Response, options: {signal?: AbortSignal; partial?: string; onProgress?: () => void} = {}) {
  const fetchFile = vi.fn(async () => response())
  const filePath = path.join(dir, 'clip.mp4')
  const result = downloadToFile({
    url: 'http://localhost:12321/api/Media/1/copies/download?copyId=a', token: 'secret', filePath,
    partial: options.partial ?? path.join(dir, '.x.part'), signal: options.signal ?? new AbortController().signal,
    fetchFile, onProgress: options.onProgress,
  })
  return {result, fetchFile, filePath}
}

describe('parseDownloadUrl', () => {
  it('accepts only the download route of a server', () => {
    expect(parseDownloadUrl('http://localhost:12321/api/Media/5/copies/download?copyId=a')).toContain('/api/Media/5/')
    expect(parseDownloadUrl('http://localhost:12321/api/Setting')).toBeNull()
    expect(parseDownloadUrl('file:///api/Media/5/copies/download')).toBeNull()
    expect(parseDownloadUrl(undefined)).toBeNull()
  })
})

it('suggests names without folders', () => {
  expect(safeFileName('../a/b:c.mp4')).toBe('.._a_b_c.mp4')
  expect(safeFileName('')).toBe('download')
})

it('names local disk problems', () => {
  expect(downloadErrorCode({code: 'ENOSPC'})).toBe('no_space')
  expect(downloadErrorCode({code: 'EPERM'})).toBe('permission_denied')
  expect(downloadErrorCode(new Error('x'))).toBe('download_failed')
})

describe('downloadToFile', () => {
  it('replaces the chosen file with the complete download and sends the token as a header', async () => {
    fs.writeFileSync(path.join(dir, 'clip.mp4'), 'old')
    const onProgress = vi.fn()
    const {result, fetchFile, filePath} = run(() => new Response('content', {headers: {'content-length': '7'}}), {onProgress})
    expect(await result).toBe(7)
    expect(fs.readFileSync(filePath, 'utf8')).toBe('content')
    expect(fs.readdirSync(dir)).toEqual(['clip.mp4'])
    expect(onProgress).toHaveBeenLastCalledWith(7, 7)
    expect(fetchFile).toHaveBeenCalledWith(expect.not.stringContaining('secret'), expect.objectContaining({headers: {Authorization: 'Bearer secret'}}))
  })

  it('copies from a temporary folder when the partial file cannot be next to the target', async () => {
    fs.mkdirSync(path.join(dir, 'temp'))
    const {result, filePath} = run(() => new Response('content'), {partial: path.join(dir, 'temp', '.x.part')})
    await result
    expect(fs.readFileSync(filePath, 'utf8')).toBe('content')
    expect(fs.readdirSync(path.join(dir, 'temp'))).toEqual([])
  })

  it.each([
    ['a truncated answer', () => new Response('cont', {headers: {'content-length': '7'}})],
    ['a server error', () => new Response('{}', {status: 404})],
  ])('keeps the existing file after %s', async (_name, response) => {
    fs.writeFileSync(path.join(dir, 'clip.mp4'), 'old')
    const {result, filePath} = run(response)
    await expect(result).rejects.toThrow()
    expect(fs.readFileSync(filePath, 'utf8')).toBe('old')
    expect(fs.readdirSync(dir)).toEqual(['clip.mp4'])
  })

  it('leaves nothing behind when stopped', async () => {
    const controller = new AbortController()
    const body = new ReadableStream({start(stream) { stream.enqueue(new TextEncoder().encode('part')) }})
    const {result} = run(() => new Response(body), {signal: controller.signal, onProgress: () => controller.abort()})
    await expect(result).rejects.toThrow()
    expect(fs.readdirSync(dir)).toEqual([])
  })
})
