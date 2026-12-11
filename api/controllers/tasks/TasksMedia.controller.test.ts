/**
 * @vitest-environment node
 */
import {beforeEach, describe, expect, it, vi} from 'vitest'
import type {ApiRequest, ApiResponse} from '../../types/http'

const {
  findMediaById,
  findByIds,
  updateById,
  findMediaTypeById,
  refreshMediaInfo,
  ensureMediaMetadata,
  fileExists,
  resolveExistingPath,
  stat,
  nasRequest,
  nasRefresh,
  refreshCloudMediaMetadata,
  readCloudMediaMetadata,
  isMediaVolumeResponsive,
  postProcessorDeps,
  readAudioFileMetadata,
  ffprobe,
  resolveFfprobeDuration,
} = vi.hoisted(() => ({
  postProcessorDeps: {current: null as null | {getAudioMetadata: (path: string) => Promise<unknown>}},
  readAudioFileMetadata: vi.fn(),
  ffprobe: vi.fn(),
  resolveFfprobeDuration: vi.fn(),
  isMediaVolumeResponsive: vi.fn(async (_path: string) => true),
  nasRequest: vi.fn(),
  nasRefresh: vi.fn(),
  refreshCloudMediaMetadata: vi.fn(),
  readCloudMediaMetadata: vi.fn(),
  findMediaById: vi.fn(),
  findByIds: vi.fn(),
  updateById: vi.fn(),
  findMediaTypeById: vi.fn(),
  refreshMediaInfo: vi.fn(),
  ensureMediaMetadata: vi.fn(),
  fileExists: vi.fn(),
  resolveExistingPath: vi.fn(),
  stat: vi.fn(),
}))

vi.mock('fs/promises', async (importOriginal) => {
  const actual = await importOriginal<typeof import('fs/promises')>()
  return {
    ...actual,
    default: {
      ...actual,
      stat,
    },
    stat,
  }
})

vi.mock('../../db/repositories/media', () => ({
  createMediaRepository: () => ({
    findById: findMediaById,
    findByIds,
    updateById,
    findByPathVariants: vi.fn(),
    findByBasenameFilesizeAndMediaType: vi.fn(),
    findByContentHash: vi.fn(),
    findByOshash: vi.fn(),
    create: vi.fn(),
  }),
}))

vi.mock('../../db/repositories/mediaTypes', () => ({
  createMediaTypesRepository: () => ({
    findById: findMediaTypeById,
  }),
}))

vi.mock('../../services/mediaPostProcess', () => ({
  createMediaPostProcessor: (deps: {getAudioMetadata: (path: string) => Promise<unknown>}) => {
    postProcessorDeps.current = deps
    return {
    refreshMediaInfo,
    processNewMedia: vi.fn(),
    ensureImageDimensions: vi.fn(),
    ensureMediaMetadata,
    }
  },
}))

vi.mock('../../services/audioFileMetadata', () => ({readAudioFileMetadata}))

vi.mock('../../utils/ffmpeg', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../../utils/ffmpeg')>()),
  ffprobe,
  resolveFfprobeDuration,
}))

vi.mock('../../services/contentHash', () => ({
  fileExists,
  resolveExistingPath,
}))

vi.mock('../../services/checkFilesExist', () => ({isMediaVolumeResponsive}))

vi.mock('../../services/zipGallery', () => ({
  isVirtualZipPath: () => false,
  getZipEntryInfo: vi.fn(),
}))

vi.mock('../../services/nas/mediaAssets', () => ({
  getNasMediaAssets: () => ({request: nasRequest, refresh: nasRefresh}),
}))

vi.mock('../../services/cloudAccounts/metadataBackfill', () => ({refreshCloudMediaMetadata}))

vi.mock('../../services/cloudAccounts/libraryMetadata', () => ({readCloudMediaMetadata}))

vi.mock('../../services/mediaSources/context', () => ({
  pinSourceDb: (db: unknown) => ({db, assertCurrent: vi.fn()}),
}))

const nasPath = 'nas://11111111-1111-4111-8111-111111111111/movie.mp4'

import createTasksMediaController from './TasksMedia.controller'

function createShared() {
  return {
    db: {drizzle: {}, path: '/tmp/db'},
    dbPath: '/tmp/db',
    withTimeout: <T>(promise: Promise<T>) => promise,
    getParserSettings: vi.fn(),
    getImageMedia: vi.fn(),
    createThumbMiddle: vi.fn(),
    createAudioThumb: vi.fn(),
  } as never
}

function createResponse() {
  const res = {
    statusCode: 200,
    body: undefined as unknown,
    status(code: number) {
      this.statusCode = code
      return this
    },
    send(payload: unknown) {
      this.body = payload
      return this
    },
  }
  return res as typeof res & ApiResponse
}

describe('TasksMedia.controller updateMediaInfo', () => {
  const controller = createTasksMediaController(createShared())

  beforeEach(() => {
    vi.clearAllMocks()
  })

  it('skips refresh when the source file is missing', async () => {
    findMediaById.mockReturnValue({
      id: 22809,
      path: '/missing/video.mp4',
      mediaTypeId: 1,
    })
    fileExists.mockResolvedValue(false)

    const req = {body: {id: 22809}} as ApiRequest
    const res = createResponse()

    await controller.updateMediaInfo(req, res)

    expect(res.statusCode).toBe(200)
    expect(res.body).toBe('success')
    expect(refreshMediaInfo).not.toHaveBeenCalled()
    expect(updateById).not.toHaveBeenCalled()
  })

  it('refreshes metadata when the source file exists', async () => {
    const media = {
      id: 22810,
      path: '/available/video.mp4',
      mediaTypeId: 1,
    }
    findMediaById.mockReturnValue(media)
    findMediaTypeById.mockReturnValue({id: 1, type: 'video'})
    fileExists.mockResolvedValue(true)
    resolveExistingPath.mockResolvedValue('/available/video.mp4')
    refreshMediaInfo.mockResolvedValue(undefined)
    stat.mockResolvedValue({size: 1234})

    const req = {body: {id: 22810}} as ApiRequest
    const res = createResponse()

    await controller.updateMediaInfo(req, res)

    expect(res.statusCode).toBe(200)
    expect(refreshMediaInfo).toHaveBeenCalledWith(media, {id: 1, type: 'video'})
    expect(updateById).toHaveBeenCalledWith(22810, {filesize: 1234})
  })

  it('answers at once for a NAS card and leaves the network probe to the background', async () => {
    findMediaById.mockReturnValue({id: 7, path: nasPath, mediaTypeId: 1})
    const res = createResponse()

    await controller.updateMediaInfo({body: {id: 7}} as ApiRequest, res)

    expect(res.body).toBe('success')
    expect(nasRequest).toHaveBeenCalledWith(7)
    expect(nasRefresh).not.toHaveBeenCalled()
    expect(refreshCloudMediaMetadata).not.toHaveBeenCalled()
  })

  it('waits for a forced NAS re-probe when the user asks to update file info', async () => {
    findMediaById.mockReturnValue({id: 7, path: nasPath, mediaTypeId: 1})
    let finish!: () => void
    nasRefresh.mockReturnValue(new Promise<boolean>(resolve => { finish = () => resolve(true) }))
    const res = createResponse()

    const pending = controller.updateMediaInfo({body: {id: 7, force: true}} as ApiRequest, res)
    await vi.waitFor(() => expect(nasRefresh).toHaveBeenCalledWith(7))
    expect(res.body).toBeUndefined()
    finish(); await pending

    expect(res.body).toBe('success')
    expect(nasRequest).not.toHaveBeenCalled()
  })

  it('reports a failed forced NAS re-probe instead of claiming success', async () => {
    findMediaById.mockReturnValue({id: 7, path: nasPath, mediaTypeId: 1})
    nasRefresh.mockRejectedValue(new Error('NAS offline'))
    const res = createResponse()

    await controller.updateMediaInfo({body: {id: 7, force: true}} as ApiRequest, res)

    expect(res.body).not.toBe('success')
    expect(res.statusCode).toBeGreaterThanOrEqual(400)
  })
})

describe('TasksMedia.controller ensureMediaMetadataBulk', () => {
  const controller = createTasksMediaController(createShared())

  beforeEach(() => {
    vi.clearAllMocks()
  })

  it('probes a batch and returns metadata items', async () => {
    findByIds.mockReturnValue([
      {id: 1, path: '/a.jpg', mediaTypeId: 2, filesize: 10},
      {id: 2, path: '/b.mp4', mediaTypeId: 1, filesize: 20},
    ])
    findMediaTypeById.mockImplementation((id: number) => (
      id === 2 ? {id: 2, type: 'image'} : {id: 1, type: 'video'}
    ))
    fileExists.mockResolvedValue(true)
    resolveExistingPath.mockImplementation(async (p: string) => p)
    stat.mockResolvedValue({size: 99})
    ensureMediaMetadata.mockImplementation(async (media: {id: number}) => ({
      id: media.id,
      width: 100,
      height: 50,
      duration: media.id === 2 ? 12 : 0,
      filesize: 99,
    }))

    const req = {body: {ids: [1, 2, 2]}} as ApiRequest
    const res = createResponse()
    await controller.ensureMediaMetadataBulk(req, res)

    expect(res.statusCode).toBe(200)
    expect(ensureMediaMetadata).toHaveBeenCalledTimes(2)
    expect(res.body).toEqual({
      items: [
        {id: 1, width: 100, height: 50, duration: 0, filesize: 99},
        {id: 2, width: 100, height: 50, duration: 12, filesize: 99},
      ],
    })
  })

  it('skips files of a drive that does not answer, asking the drive once', async () => {
    findByIds.mockReturnValue([
      {id: 3, path: '/Volumes/Share/a.jpg', mediaTypeId: 2},
      {id: 4, path: '/Volumes/Share/b.jpg', mediaTypeId: 2},
      {id: 5, path: '/Volumes/Here/c.jpg', mediaTypeId: 2},
    ])
    findMediaTypeById.mockReturnValue({id: 2, type: 'image'})
    isMediaVolumeResponsive.mockImplementation(async (p: string) => !p.startsWith('/Volumes/Share'))
    fileExists.mockResolvedValue(true)
    resolveExistingPath.mockImplementation(async (p: string) => p)
    stat.mockResolvedValue({size: 1})
    ensureMediaMetadata.mockImplementation(async (media: {id: number}) => ({id: media.id, width: 1, height: 1, duration: 0, filesize: 1}))
    const res = createResponse()

    await controller.ensureMediaMetadataBulk({body: {ids: [3, 4, 5]}} as ApiRequest, res)

    expect(isMediaVolumeResponsive).toHaveBeenCalledTimes(2)
    expect(fileExists).toHaveBeenCalledTimes(1)
    expect(fileExists).toHaveBeenCalledWith('/Volumes/Here/c.jpg')
    expect(res.body).toEqual({items: [{id: 5, width: 1, height: 1, duration: 0, filesize: 1}]})
    isMediaVolumeResponsive.mockImplementation(async () => true)
  })

  it('returns known NAS metadata without waiting for the probe', async () => {
    findByIds.mockReturnValue([{id: 8, path: nasPath, mediaTypeId: 1}])
    readCloudMediaMetadata.mockReturnValue({id: 8, path: nasPath, width: 0, height: 0, duration: 0, filesize: 5})
    const res = createResponse()

    await controller.ensureMediaMetadataBulk({body: {ids: [8]}} as ApiRequest, res)

    expect(nasRequest).toHaveBeenCalledWith(8)
    expect(refreshCloudMediaMetadata).not.toHaveBeenCalled()
    expect(res.body).toEqual({items: [{id: 8, path: nasPath, width: 0, height: 0, duration: 0, filesize: 5}]})
  })
})

describe('TasksMedia.controller getAudioMetadata', () => {
  createTasksMediaController(createShared())
  const getAudioMetadata = (path: string) => postProcessorDeps.current!.getAudioMetadata(path)

  beforeEach(() => {
    vi.clearAllMocks()
  })

  it('uses the in-process read and does not start ffprobe', async () => {
    const metadata = {duration: 215, bitrate: 320000, codec: 'mp3', title: 'Song', artist: 'Band', album: 'Record'}
    readAudioFileMetadata.mockResolvedValue(metadata)

    await expect(getAudioMetadata('/music/song.mp3')).resolves.toEqual(metadata)
    expect(readAudioFileMetadata).toHaveBeenCalledWith('/music/song.mp3')
    expect(ffprobe).not.toHaveBeenCalled()
  })

  it.each([
    ['gives no duration', () => readAudioFileMetadata.mockResolvedValue(null)],
    ['fails', () => readAudioFileMetadata.mockRejectedValue(new Error('Unsupported file type'))],
  ])('falls back to ffprobe when the in-process read %s', async (_label, arrange) => {
    arrange()
    ffprobe.mockResolvedValue({
      format: {duration: 61.9, bit_rate: 96000, tags: {TITLE: 'Track', ARTIST: 'Artist', ALBUM: 'Album'}},
      streams: [{codec_type: 'audio', codec_name: 'amr_wb'}],
    })
    resolveFfprobeDuration.mockResolvedValue(61.9)

    await expect(getAudioMetadata('/music/voice.awb')).resolves.toEqual({
      duration: 61,
      bitrate: 96000,
      codec: 'amr_wb',
      title: 'Track',
      artist: 'Artist',
      album: 'Album',
    })
    expect(ffprobe).toHaveBeenCalledWith('/music/voice.awb')
  })
})
