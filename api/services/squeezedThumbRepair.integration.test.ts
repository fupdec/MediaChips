/** @vitest-environment node */
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterAll, beforeAll, describe, expect, it} from 'vitest'
import {getFfmpegPath, getFfprobePath} from '../utils/ffmpegPaths'
import {extractVideoFrame, extractVideoThumbnail, ffprobe, runFfmpeg} from '../utils/ffmpeg'
import {repairSqueezedThumb} from './squeezedThumbRepair'
import {generateVideoGrid} from './videoGrid'

const available = fs.existsSync(getFfmpegPath()) && fs.existsSync(getFfprobePath())

describe.skipIf(!available)('anamorphic video pictures', () => {
  let directory = '', input = ''
  beforeAll(async () => {
    directory = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-anamorphic-'))
    input = path.join(directory, 'input.mp4')
    await runFfmpeg([
      '-f', 'lavfi', '-i', 'color=c=white:size=1440x1080:rate=5:duration=2', '-vf', 'setsar=4/3',
      '-c:v', 'libx264', '-preset', 'ultrafast', '-pix_fmt', 'yuv420p', '-y', input,
    ])
  }, 60_000)
  afterAll(() => fs.rmSync(directory, {recursive: true, force: true}))

  const sizeOf = async (file: string) => {
    const {width, height} = (await ffprobe(file)).streams[0]!
    return {width, height}
  }

  it('creates thumbnails with the shown aspect ratio', async () => {
    const outputPath = path.join(directory, 'thumb.jpg')
    await extractVideoThumbnail({input, outputPath, height: 320})
    expect(await sizeOf(outputPath)).toEqual({width: 569, height: 320})
    expect(await repairSqueezedThumb(outputPath)).toBe(false)
  }, 60_000)

  it('fills timeline tiles without black bars', async () => {
    await generateVideoGrid({input, output: '1.jpg', cols: 3, rows: 3, width: 480}, directory)
    const grid = path.join(directory, 'media/videos/grids/1.jpg')
    const {width, height} = await sizeOf(grid)
    expect(width! / height!).toBeCloseTo(16 / 9, 1)
    const {default: sharp} = await import('sharp')
    const {channels} = await sharp(grid).stats()
    expect(channels[0]!.mean).toBeGreaterThan(250)
  }, 60_000)

  it('stretches a frame saved squeezed by an older version, once', async () => {
    const output = path.join(directory, 'old.jpg')
    await extractVideoFrame({input, output, vf: 'scale=-1:320'})
    expect(await sizeOf(output)).toEqual({width: 427, height: 320})
    expect(await repairSqueezedThumb(output)).toBe(true)
    const {default: sharp} = await import('sharp')
    expect(await sharp(fs.readFileSync(output)).metadata()).toMatchObject({width: 569, height: 320})
    expect(await repairSqueezedThumb(output)).toBe(false)
  }, 60_000)

  it('leaves missing files and ordinary pictures alone', async () => {
    expect(await repairSqueezedThumb(path.join(directory, 'none.jpg'))).toBe(false)
    const {default: sharp} = await import('sharp')
    const file = path.join(directory, 'upload.jpg')
    await sharp({create: {width: 400, height: 300, channels: 3, background: 'red'}}).jpeg().toFile(file)
    const before = fs.readFileSync(file)
    expect(await repairSqueezedThumb(file)).toBe(false)
    expect(fs.readFileSync(file).equals(before)).toBe(true)
  })
})
