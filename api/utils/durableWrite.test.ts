import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import {afterEach, describe, expect, it, vi} from 'vitest'
import {writeFileDurably} from './durableWrite'

const dirs: string[] = []
afterEach(() => {
  vi.restoreAllMocks()
  for (const dir of dirs.splice(0)) fs.rmSync(dir, {recursive: true, force: true})
})
const temp = () => { const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-durable-')); dirs.push(dir); return dir }

describe('durable writes', () => {
  it('replaces a file without leaving working files and keeps the requested mode', () => {
    const dir = temp()
    const file = path.join(dir, 'nested', 'config.json')
    writeFileDurably(file, '{"a":1}')
    writeFileDurably(file, '{"a":2}', {mode: 0o600})
    expect(fs.readFileSync(file, 'utf8')).toBe('{"a":2}')
    expect(fs.readdirSync(path.dirname(file))).toEqual(['config.json'])
    if (process.platform !== 'win32') expect(fs.statSync(file).mode & 0o777).toBe(0o600)
  })

  it('leaves the previous file whole when the write fails', () => {
    const dir = temp()
    const file = path.join(dir, 'config.json')
    fs.writeFileSync(file, 'previous')
    vi.spyOn(fs, 'fsyncSync').mockImplementationOnce(() => { throw Object.assign(new Error('disk gone'), {code: 'EIO'}) })
    expect(() => writeFileDurably(file, 'next')).toThrow('disk gone')
    expect(fs.readFileSync(file, 'utf8')).toBe('previous')
    expect(fs.readdirSync(dir)).toEqual(['config.json'])
  })

  it('writes in place only when the caller allows it for a refused rename', () => {
    const dir = temp()
    const file = path.join(dir, 'config.json')
    fs.writeFileSync(file, 'previous')
    const busy = () => { throw Object.assign(new Error('busy'), {code: 'EBUSY'}) }
    vi.spyOn(fs, 'renameSync').mockImplementationOnce(busy)
    expect(() => writeFileDurably(file, 'next')).toThrow('busy')
    expect(fs.readFileSync(file, 'utf8')).toBe('previous')
    vi.spyOn(fs, 'renameSync').mockImplementationOnce(busy)
    writeFileDurably(file, 'next', {inPlaceWhenRenameFails: error => error.code === 'EBUSY'})
    expect(fs.readFileSync(file, 'utf8')).toBe('next')
    expect(fs.readdirSync(dir)).toEqual(['config.json'])
  })

  it('never replaces an existing file in exclusive mode', () => {
    const dir = temp()
    const file = path.join(dir, 'master.key')
    writeFileDurably(file, 'first', {exclusive: true})
    expect(() => writeFileDurably(file, 'second', {exclusive: true})).toThrow(expect.objectContaining({code: 'EEXIST'}))
    expect(fs.readFileSync(file, 'utf8')).toBe('first')
    expect(fs.readdirSync(dir)).toEqual(['master.key'])
  })
})
