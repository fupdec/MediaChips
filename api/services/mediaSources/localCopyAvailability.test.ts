// @vitest-environment node
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import type {MediaCopy} from '../../../shared/mediaCopies'
import {withLocalAvailability} from './localCopyAvailability'

const copy = (filePath: string, values: Partial<MediaCopy> = {}): MediaCopy => ({id: filePath, path: filePath, provider: 'local',
  availability: 'unknown', verifiedAt: null, verified: false, ...values})

describe('withLocalAvailability', () => {
  let directory: string
  beforeEach(() => { directory = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-local-availability-')) })
  afterEach(() => fs.rmSync(directory, {recursive: true, force: true}))

  it('reports whether a local file is on disk, whatever was recorded before', async () => {
    const present = path.join(directory, 'present.mp4')
    fs.writeFileSync(present, 'movie')
    const result = await withLocalAvailability([copy(present), copy(present, {availability: 'unavailable'}),
      copy(path.join(directory, 'missing.mp4'), {availability: 'available'})])
    expect(result.map(row => row.availability)).toEqual(['available', 'available', 'unavailable'])
  })

  it('does not check network copies and web videos', async () => {
    const exists = vi.fn(async () => true)
    const copies = [copy('nas://11111111-1111-4111-8111-111111111111/movie.mp4', {provider: 'nas', availability: 'unavailable'}),
      copy('https://www.youtube.com/watch?v=dQw4w9WgXcQ')]
    expect(await withLocalAvailability(copies, {exists})).toEqual(copies)
    expect(exists).not.toHaveBeenCalled()
  })

  it('keeps a hung or failing disk unknown without holding back other copies', async () => {
    const exists = (file: string) => file === '/hung' ? new Promise<boolean>(() => {})
      : file === '/broken' ? Promise.reject(new Error('EIO')) : Promise.resolve(true)
    const result = await withLocalAvailability([copy('/hung', {availability: 'available'}), copy('/broken'), copy('/fine')], {exists, timeoutMs: 20})
    expect(result.map(row => row.availability)).toEqual(['unknown', 'unknown', 'available'])
  })
})
