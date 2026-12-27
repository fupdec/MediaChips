/**
 * @vitest-environment node
 */
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, describe, expect, it} from 'vitest'
import {getFfmpegPath, getFfprobePath} from './ffmpegPaths'

const previousFfmpeg = process.env.FFMPEG_PATH
const previousFfprobe = process.env.FFPROBE_PATH

afterEach(() => {
  if (previousFfmpeg === undefined) delete process.env.FFMPEG_PATH
  else process.env.FFMPEG_PATH = previousFfmpeg

  if (previousFfprobe === undefined) delete process.env.FFPROBE_PATH
  else process.env.FFPROBE_PATH = previousFfprobe
})

describe('ffmpegPaths', () => {
  it('uses FFMPEG_PATH and FFPROBE_PATH when those files exist', () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-ffmpeg-paths-'))
    const ffmpeg = path.join(dir, 'ffmpeg')
    const ffprobe = path.join(dir, 'ffprobe')
    fs.writeFileSync(ffmpeg, '')
    fs.writeFileSync(ffprobe, '')

    process.env.FFMPEG_PATH = ffmpeg
    process.env.FFPROBE_PATH = ffprobe

    expect(getFfmpegPath()).toBe(ffmpeg)
    expect(getFfprobePath()).toBe(ffprobe)

    fs.rmSync(dir, {recursive: true, force: true})
  })

  it('falls back to the bundled binaries when env paths are missing', () => {
    process.env.FFMPEG_PATH = path.join(os.tmpdir(), 'mc-missing-ffmpeg')
    process.env.FFPROBE_PATH = path.join(os.tmpdir(), 'mc-missing-ffprobe')

    const ffmpeg = getFfmpegPath()
    const ffprobe = getFfprobePath()

    expect(ffmpeg).not.toBe(process.env.FFMPEG_PATH)
    expect(ffprobe).not.toBe(process.env.FFPROBE_PATH)
    expect(typeof ffmpeg).toBe('string')
    expect(typeof ffprobe).toBe('string')
    expect(ffmpeg.length).toBeGreaterThan(0)
    expect(ffprobe.length).toBeGreaterThan(0)
  })
})
