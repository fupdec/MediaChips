/**
 * @vitest-environment node
 */
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'

const {readEmbeddedAudioCover, writeImageBufferThumbTo, extractAudioCoverArt} = vi.hoisted(() => ({
  readEmbeddedAudioCover: vi.fn(),
  writeImageBufferThumbTo: vi.fn(),
  extractAudioCoverArt: vi.fn(),
}))

vi.mock('../../services/audioFileMetadata', () => ({readEmbeddedAudioCover}))

vi.mock('../../services/folderThumb', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../../services/folderThumb')>()),
  writeImageBufferThumbTo,
}))

vi.mock('../../utils/ffmpeg', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../../utils/ffmpeg')>()),
  extractAudioCoverArt,
}))

import createTaskControllerShared from './taskControllerShared'

describe('taskControllerShared createAudioThumb', () => {
  let dbPath: string

  beforeEach(() => {
    vi.clearAllMocks()
    dbPath = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-audio-thumb-'))
  })

  afterEach(() => {
    fs.rmSync(dbPath, {recursive: true, force: true})
  })

  const createAudioThumb = (file: string, id: number) =>
    createTaskControllerShared({path: dbPath, drizzle: {}} as never).createAudioThumb(file, id)

  it('writes the embedded cover without starting ffmpeg', async () => {
    const data = new Uint8Array([1, 2, 3])
    readEmbeddedAudioCover.mockResolvedValue({format: 'image/jpeg', data})
    writeImageBufferThumbTo.mockResolvedValue(undefined)

    await expect(createAudioThumb('/music/song.flac', 7)).resolves.toBe(true)
    expect(writeImageBufferThumbTo).toHaveBeenCalledWith(data, path.join(dbPath, 'media/audios/thumbs', '7.jpg'))
    expect(extractAudioCoverArt).not.toHaveBeenCalled()
  })

  it.each([
    ['the file has no embedded cover', () => readEmbeddedAudioCover.mockResolvedValue(null)],
    ['the file cannot be read', () => readEmbeddedAudioCover.mockRejectedValue(new Error('Unsupported file type'))],
    ['the cover bytes are not an image', () => {
      readEmbeddedAudioCover.mockResolvedValue({format: 'image/jpeg', data: new Uint8Array([0])})
      writeImageBufferThumbTo.mockRejectedValue(new Error('Input buffer contains unsupported image format'))
    }],
  ])('falls back to ffmpeg when %s', async (_label, arrange) => {
    arrange()
    extractAudioCoverArt.mockResolvedValue(undefined)

    await expect(createAudioThumb('/music/voice.awb', 8)).resolves.toBe(true)
    expect(extractAudioCoverArt).toHaveBeenCalledWith(expect.objectContaining({
      input: '/music/voice.awb',
      outputPath: path.join(dbPath, 'media/audios/thumbs', '8.jpg'),
    }))
  })

  it('reports false when ffmpeg finds no cover either', async () => {
    readEmbeddedAudioCover.mockResolvedValue(null)
    extractAudioCoverArt.mockRejectedValue(new Error('Stream map matches no streams'))

    await expect(createAudioThumb('/music/plain.mp3', 9)).resolves.toBe(false)
  })
})
