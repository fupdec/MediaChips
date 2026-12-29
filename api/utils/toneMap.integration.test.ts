/** @vitest-environment node */
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterAll, beforeAll, describe, expect, it} from 'vitest'
import {getFfmpegPath, getFfprobePath} from './ffmpegPaths'
import {convertVideoFile, extractVideoThumbnail, ffprobe, runFfmpeg} from './ffmpeg'
import {buildShortSideCapFilter} from './ffprobeMath'
import {resolveToneMapFilter} from './toneMap'
import {generateVideoGrid} from '../services/videoGrid'
import {buildFfmpegLiveArgs} from '../services/transcode/liveStreamFfmpegArgs'

const available = fs.existsSync(getFfmpegPath()) && fs.existsSync(getFfprobePath())

it('leaves ordinary video alone', async () => {
  for (const transfer of [undefined, null, 'bt709', 'unknown']) expect(await resolveToneMapFilter(transfer)).toBeNull()
})

describe.skipIf(!available)('video colours and size', () => {
  let directory = ''
  const file = (name: string) => path.join(directory, name)
  beforeAll(async () => {
    directory = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-tonemap-'))
    // Reference white (203 nits), which an unconverted picture shows as grey.
    for (const [transfer, level] of [['smpte2084', 573], ['arib-std-b67', 721]]) {
      await runFfmpeg([
        '-f', 'lavfi', '-i', 'color=c=gray:size=640x360:rate=5:duration=2',
        '-vf', `format=yuv420p10le,geq=lum=${level}:cb=512:cr=512`, '-c:v', 'libx265', '-preset', 'ultrafast',
        '-x265-params', `log-level=error:colorprim=bt2020:transfer=${transfer}:colormatrix=bt2020nc`,
        '-y', file(`${transfer}.mp4`),
      ])
    }
    await runFfmpeg([
      '-f', 'lavfi', '-i', 'testsrc=size=1080x1920:rate=5:duration=1', '-c:v', 'libx264', '-preset', 'ultrafast',
      '-pix_fmt', 'yuv420p', '-y', file('portrait.mp4'),
    ])
  }, 60_000)
  afterAll(() => fs.rmSync(directory, {recursive: true, force: true}))

  const brightness = async (picture: string) => {
    const {default: sharp} = await import('sharp')
    return (await sharp(fs.readFileSync(picture)).stats()).channels.map(({mean}) => Math.round(mean))
  }

  it.each(['smpte2084', 'arib-std-b67'])('converts %s in thumbnails and timeline frames', async (transfer) => {
    const input = file(`${transfer}.mp4`)
    expect((await ffprobe(input)).streams[0]).toMatchObject({color_transfer: transfer})
    await extractVideoThumbnail({input, outputPath: file('thumb.jpg'), height: 320})
    await generateVideoGrid({input, output: '1.jpg', cols: 3, rows: 3, width: 480}, directory)
    const thumb = await brightness(file('thumb.jpg'))
    const grid = await brightness(file('media/videos/grids/1.jpg'))
    for (const channel of thumb) expect(Math.abs(channel - 214)).toBeLessThanOrEqual(5)
    expect(Math.abs(thumb[0]! - grid[0]!)).toBeLessThanOrEqual(4)
  }, 60_000)

  it('tags converted and transcoded HDR as ordinary video', async () => {
    const input = file('smpte2084.mp4')
    await convertVideoFile(input, file('converted.mp4'), {codec: 'h264', resolution: 480, quality: 'economy'})
    const live = buildFfmpegLiveArgs({inputPath: input, maxHeight: 480, toneMap: await resolveToneMapFilter('smpte2084')})
    await runFfmpeg([...live.slice(0, -1), '-y', file('live.mp4')])
    for (const name of ['converted.mp4', 'live.mp4']) {
      expect((await ffprobe(file(name))).streams[0]).toMatchObject({color_transfer: 'bt709', color_primaries: 'bt709', color_space: 'bt709', pix_fmt: 'yuv420p'})
    }
  }, 60_000)

  it.each([[1080, 1080, 1920], [720, 720, 1280], [2160, 1080, 1920]])('caps portrait video at %ip by its short side', async (limit, width, height) => {
    const output = file(`portrait-${limit}.mp4`)
    await runFfmpeg(['-i', file('portrait.mp4'), '-vf', buildShortSideCapFilter(limit), '-c:v', 'libx264', '-preset', 'ultrafast', '-y', output])
    expect((await ffprobe(output)).streams[0]).toMatchObject({width, height})
  }, 60_000)
})
