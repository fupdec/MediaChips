import { promises as fsPromises } from 'fs'
import { describe, it, expect, vi, beforeEach } from 'vitest'

const findById = vi.fn()

vi.mock('../../api/db/repositories/media', () => ({
  createMediaRepository: () => ({
    findById,
  }),
}))

vi.mock('../server/resolvePathCache', () => ({
  clearResolvedPathCache: vi.fn(),
}))

const allowLocalPath = vi.fn(() => true)
vi.mock('../../api/services/originals/localPathAccess', () => ({
  createLocalOriginalPathCheck: () => allowLocalPath,
}))

import {
  checkBatchDiskSpace,
  estimateSeconds,
  prepareMoveItems,
  prepareRename,
} from './moveFile'

describe('estimateSeconds', () => {
  it('returns at least one second for small batches', () => {
    expect(estimateSeconds(0, 0)).toBe(1)
    expect(estimateSeconds(1024, 0)).toBe(1)
  })

  it('estimates longer copy times for large cross-device batches', () => {
    const bytes = 800 * 1024 * 1024

    expect(estimateSeconds(bytes, bytes)).toBeGreaterThan(1)
    expect(estimateSeconds(bytes, 0)).toBeLessThan(estimateSeconds(bytes, bytes))
  })
})

describe('prepareMoveItems', () => {
  beforeEach(() => {
    vi.restoreAllMocks()
    findById.mockReset()
    allowLocalPath.mockReset()
    allowLocalPath.mockReturnValue(true)
    vi.spyOn(fsPromises, 'stat').mockRejectedValue(new Error('missing'))
  })

  it('refuses a destination outside the library', async () => {
    findById.mockReturnValue({id: 5, path: '/library/movie.mp4'})
    allowLocalPath.mockReturnValue(false)

    const result = await prepareMoveItems({drizzle: {}} as never, [{id: 5, folder: '/etc'}])

    expect(result.prepared).toEqual([
      expect.objectContaining({
        id: 5,
        error: {code: 'ACCESS_DENIED', message: 'Destination is outside the library'},
      }),
    ])
  })

  it('marks missing database rows as DB_NOT_FOUND', async () => {
    findById.mockReturnValue(null)

    const result = await prepareMoveItems({drizzle: {}} as never, [{id: 42, folder: '/dest'}])

    expect(result.prepared).toEqual([
      {
        id: 42,
        error: {code: 'DB_NOT_FOUND', message: 'Media not found in database'},
      },
    ])
    expect(result.totalBytes).toBe(0)
    expect(result.bytesNeedingCopy).toBe(0)
  })

  it('skips items that already resolve to the destination path', async () => {
    findById.mockReturnValue({id: 5, path: '/dest/movie.mp4'})
    vi.spyOn(fsPromises, 'stat').mockImplementation(async (targetPath) => {
      if (String(targetPath) === '/dest/movie.mp4') {
        return {size: 4096, isDirectory: () => false} as never
      }
      throw new Error('missing')
    })

    const result = await prepareMoveItems({drizzle: {}} as never, [{id: 5, folder: '/dest'}])

    expect(result.prepared).toEqual([
      expect.objectContaining({
        id: 5,
        fileName: 'movie.mp4',
        folder: '/dest',
        oldPath: '/dest/movie.mp4',
        newPath: '/dest/movie.mp4',
        skip: true,
        size: 4096,
      }),
    ])
  })
})

describe('checkBatchDiskSpace', () => {
  it('returns null when no cross-device copies are required', async () => {
    await expect(checkBatchDiskSpace([
      {id: 1, oldPath: '/a.mp4', newPath: '/b/a.mp4', size: 100, crossDevice: false},
    ], 0)).resolves.toBeNull()
  })
})

describe('prepareRename', () => {
  beforeEach(() => {
    vi.restoreAllMocks()
    vi.spyOn(fsPromises, 'stat').mockRejectedValue(new Error('missing'))
  })

  it('returns NOT_FOUND when the source file is missing', async () => {
    const result = await prepareRename('/missing/old.mp4', '/dest/new.mp4')

    expect(result.error).toEqual({
      code: 'NOT_FOUND',
      message: 'Source file not found',
    })
  })
})

describe('checkBatchDiskSpace per device', () => {
  it('checks each disk on its own, although all of them are under the same root', async () => {
    vi.restoreAllMocks()
    const devices: Record<string, number> = {'/disk-a': 1, '/disk-b': 2}
    const free: Record<string, number> = {'/disk-a': 10, '/disk-b': 1000}
    vi.spyOn(fsPromises, 'stat').mockImplementation((async (target: string) => {
      if (!(target in devices)) throw new Error('missing')
      return {dev: devices[target], isDirectory: () => true}
    }) as never)
    vi.spyOn(fsPromises, 'statfs').mockImplementation((async (target: string) => ({bavail: free[target], bsize: 1})) as never)

    const item = (id: number, folder: string, size: number, crossDevice = true) => ({
      id, folder, fileName: `${id}.mp4`, newPath: `${folder}/${id}.mp4`, size, crossDevice,
    })
    // The rename on the nearly full disk needs no space and must not stand in for the other disk.
    expect(await checkBatchDiskSpace([item(1, '/disk-a', 500, false), item(2, '/disk-b', 500)], 500)).toBeNull()
    expect(await checkBatchDiskSpace([item(1, '/disk-b', 500), item(2, '/disk-a', 50)], 550))
      .toMatchObject({required: 50, available: 10})
    vi.restoreAllMocks()
  })
})
