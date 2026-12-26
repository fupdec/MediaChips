// @vitest-environment node
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import fsp from 'fs/promises'
import os from 'os'
import path from 'path'
import {isCaseOnlyRename} from './caseOnlyRename'
import {renameEntry} from '../services/browseOperations'
import {moveFile, prepareRename} from '../../app/tasks/moveFile'

let dir = ''
let ignoresCase = false
beforeEach(async () => {
  dir = await fsp.realpath(await fsp.mkdtemp(path.join(os.tmpdir(), 'mc-case-')))
  await fsp.writeFile(path.join(dir, 'photo.jpg'), 'x')
  ignoresCase = await fsp.access(path.join(dir, 'PHOTO.jpg')).then(() => true, () => false)
})
afterEach(() => fsp.rm(dir, {recursive: true, force: true}))

describe('renaming only the letter case', () => {
  it('recognizes the same file, and only there where the disk ignores case', async () => {
    expect(await isCaseOnlyRename(path.join(dir, 'photo.jpg'), path.join(dir, 'Photo.jpg'))).toBe(ignoresCase)
    expect(await isCaseOnlyRename(path.join(dir, 'photo.jpg'), path.join(dir, 'other.jpg'))).toBe(false)
    expect(await isCaseOnlyRename(path.join(dir, 'photo.jpg'), path.join(dir, 'photo.jpg'))).toBe(false)
  })

  it('renames by path', async () => {
    const from = path.join(dir, 'photo.jpg'), to = path.join(dir, 'Photo.jpg')
    expect((await prepareRename(from, to)).error).toBeUndefined()
    await moveFile(from, to)
    expect(await fsp.readdir(dir)).toEqual(['Photo.jpg'])
  })

  it('renames in the file browser and still refuses a taken name', async () => {
    await renameEntry(path.join(dir, 'photo.jpg'), 'Photo.jpg', dir)
    expect(await fsp.readdir(dir)).toEqual(['Photo.jpg'])
    await fsp.writeFile(path.join(dir, 'other.jpg'), 'keep')
    await expect(renameEntry(path.join(dir, 'Photo.jpg'), 'other.jpg', dir)).rejects.toMatchObject({status: 409})
    expect(await fsp.readFile(path.join(dir, 'other.jpg'), 'utf8')).toBe('keep')
  })
})
