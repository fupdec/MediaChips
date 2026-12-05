import {beforeEach, describe, expect, it, vi} from 'vitest'

const {app, updateItem, resolveMediaById, updateMediaInfo, getMediaItems} = vi.hoisted(() => ({
  app: {dbPath: 'a', baseUrl: 'http://server-a'},
  updateItem: vi.fn(),
  resolveMediaById: vi.fn(),
  updateMediaInfo: vi.fn(async () => ({})),
  getMediaItems: vi.fn(async ({ids}: {ids: number[]}) => ({
    data: {
      items: ids.map((id) => ({
        id,
        name: `media-${id}`,
        path: `/videos/${id}.mp4`,
        filesize: id * 10,
      })),
    },
  })),
}))

vi.mock('@/services/typedApi', () => ({
  typedApi: {
    updateMediaInfo,
    getMediaItems,
  },
}))

vi.mock('@/stores/dialogs', () => ({
  useDialogsStore: () => ({
    mediaEditing: {show: false, media: null},
  }),
}))

vi.mock('@/stores/items', () => ({useItemsStore: () => ({updateItem, resolveMediaById})}))
vi.mock('@/stores/app', () => ({useAppStore: () => app}))
vi.mock('@/services/apiClient', () => ({getApiBaseUrl: () => app.baseUrl}))

import {nasMediaPath} from '@shared/remoteMedia'
import {
  pickMediaFileInfo,
  refreshMediaFileInfo,
  refreshMediaFileInfoMany,
} from './mediaFileInfoService'

function response(id: number, filesize = id * 10) {
  return {data: {items: [{id, name: `media-${id}`, path: `/videos/${id}.mp4`, filesize}]}}
}
function deferred<T>() {
  let resolve!: (value: T) => void
  const promise = new Promise<T>(done => { resolve = done })
  return {promise, resolve}
}
beforeEach(() => {
  vi.resetAllMocks()
  app.dbPath = 'a'
  app.baseUrl = 'http://server-a'
  updateMediaInfo.mockResolvedValue({})
  getMediaItems.mockImplementation(async ({ids}) => response(ids[0]))
})

describe('pickMediaFileInfo', () => {
  it('keeps only file metadata fields', () => {
    expect(pickMediaFileInfo({
      id: 1,
      name: 'clip',
      path: '/videos/clip.mp4',
      basename: 'clip.mp4',
      ext: 'mp4',
      filesize: 1024,
      duration: 90,
      width: 1920,
      height: 1080,
      codec: 'h264',
      bitrate: 8000000,
      fps: 24,
      orientation: 1,
      rating: 5,
      tags: [{tagId: 7}],
    })).toEqual({
      name: 'clip',
      path: '/videos/clip.mp4',
      basename: 'clip.mp4',
      ext: 'mp4',
      filesize: 1024,
      duration: 90,
      width: 1920,
      height: 1080,
      codec: 'h264',
      bitrate: 8000000,
      fps: 24,
      orientation: 1,
    })
  })
})

describe('refreshMediaFileInfoMany', () => {

  it('refreshes ids with bounded concurrency and returns successes', async () => {
    let inFlight = 0
    let maxInFlight = 0
    updateMediaInfo.mockImplementation(async () => {
      inFlight += 1
      maxInFlight = Math.max(maxInFlight, inFlight)
      await new Promise((resolve) => setTimeout(resolve, 5))
      inFlight -= 1
      return {}
    })

    const updated = await refreshMediaFileInfoMany([1, 2, 3, 4], 2)
    expect(updated).toEqual([1, 2, 3, 4])
    expect(maxInFlight).toBeLessThanOrEqual(2)
    expect(maxInFlight).toBeGreaterThan(1)
    expect(updateMediaInfo).toHaveBeenCalledTimes(4)
  })

  it('forces the re-probe and sends NAS cards one at a time next to local ones', async () => {
    const nas = new Set([2, 3, 4])
    resolveMediaById.mockImplementation((id: number) => ({
      id, path: nas.has(id) ? nasMediaPath('11111111-1111-4111-8111-111111111111', `${id}.mp4`) : `/videos/${id}.mp4`,
    }))
    let nasInFlight = 0, maxNasInFlight = 0, localInFlight = 0, maxLocalInFlight = 0
    updateMediaInfo.mockImplementation(async (id: number) => {
      if (nas.has(id)) maxNasInFlight = Math.max(maxNasInFlight, ++nasInFlight)
      else maxLocalInFlight = Math.max(maxLocalInFlight, ++localInFlight)
      await new Promise((resolve) => setTimeout(resolve, 5))
      if (nas.has(id)) nasInFlight -= 1
      else localInFlight -= 1
      return {}
    })

    expect(await refreshMediaFileInfoMany([1, 2, 3, 4, 5, 6], 4, {force: true})).toEqual([1, 2, 3, 4, 5, 6])
    expect(maxNasInFlight).toBe(1)
    expect(maxLocalInFlight).toBe(3)
    expect(updateMediaInfo).toHaveBeenCalledWith(2, {force: true})
    expect(updateMediaInfo).toHaveBeenCalledWith(1, {force: true})
  })

  it('keeps automatic refreshes unforced and at full concurrency', async () => {
    resolveMediaById.mockReturnValue({path: nasMediaPath('11111111-1111-4111-8111-111111111111', 'a.mp4')})
    await refreshMediaFileInfoMany([1, 2], 2)
    expect(updateMediaInfo).toHaveBeenCalledWith(1)
    expect(resolveMediaById).not.toHaveBeenCalled()
  })
})


describe('file metadata refresh isolation', () => {
  it('shares overlapping refreshes in one library', async () => {
    const probe = deferred<{}>()
    updateMediaInfo.mockReturnValueOnce(probe.promise)
    const first = refreshMediaFileInfo(1)
    const second = refreshMediaFileInfo(1)
    expect(updateMediaInfo).toHaveBeenCalledTimes(1)
    probe.resolve({})
    expect(await first).toEqual(await second)
    expect(getMediaItems).toHaveBeenCalledTimes(1)
    expect(updateItem).toHaveBeenCalledTimes(1)
  })

  it('does not let a forced refresh reuse an automatic one in flight', async () => {
    const quiet = deferred<{}>()
    updateMediaInfo.mockReturnValueOnce(quiet.promise)
    const automatic = refreshMediaFileInfo(1)
    const forced = refreshMediaFileInfo(1, {force: true})
    expect(updateMediaInfo).toHaveBeenNthCalledWith(2, 1, {force: true})
    quiet.resolve({})
    await Promise.all([automatic, forced])
  })

  it.each(['library', 'server'])('separates refreshes when switching %s during a probe', async mode => {
    const old = deferred<{}>()
    updateMediaInfo.mockReturnValueOnce(old.promise)
    const first = refreshMediaFileInfo(1)
    if (mode === 'library') app.dbPath = 'b'
    else app.baseUrl = 'http://server-b'
    const fresh = await refreshMediaFileInfo(1)
    expect(fresh?.filesize).toBe(10)
    expect(updateMediaInfo).toHaveBeenCalledTimes(2)
    old.resolve({})
    expect(await first).toBeNull()
    expect(getMediaItems).toHaveBeenCalledTimes(1)
    expect(updateItem).toHaveBeenCalledTimes(1)
  })

  it('does not apply a metadata response from the previous library', async () => {
    const old = deferred<ReturnType<typeof response>>()
    getMediaItems.mockReturnValueOnce(old.promise)
    const first = refreshMediaFileInfo(1)
    await Promise.resolve()
    expect(getMediaItems).toHaveBeenCalledTimes(1)
    app.dbPath = 'b'
    old.resolve(response(1, 999))
    expect(await first).toBeNull()
    expect(updateItem).not.toHaveBeenCalled()
  })

  it('does not continue queued probes in a different library', async () => {
    const old = deferred<{}>()
    updateMediaInfo.mockReturnValueOnce(old.promise)
    const first = refreshMediaFileInfoMany([1, 2, 3], 1)
    app.dbPath = 'b'
    old.resolve({})
    expect(await first).toEqual([])
    expect(updateMediaInfo).toHaveBeenCalledTimes(1)
    expect(getMediaItems).not.toHaveBeenCalled()
  })

  it('deduplicates a serial batch and excludes invalid ids', async () => {
    expect(await refreshMediaFileInfoMany([1, 1, 2, 1, 0, -1, NaN, Infinity, 1.5], 1)).toEqual([1, 2])
    expect(updateMediaInfo).toHaveBeenCalledTimes(2)
  })

  it.each([0, -1, NaN, Infinity, 1.5])('does not probe invalid id %s', async id => {
    expect(await refreshMediaFileInfo(id)).toBeNull()
    expect(updateMediaInfo).not.toHaveBeenCalled()
  })
})
