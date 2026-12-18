/** @vitest-environment node */
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterAll, expect, it} from 'vitest'
import {getFfmpegPath, getFfprobePath} from '../utils/ffmpegPaths'
import {ffprobe, runFfmpeg} from '../utils/ffmpeg'
import {generateVideoGrid} from './videoGrid'

const available = fs.existsSync(getFfmpegPath()) && fs.existsSync(getFfprobePath())
let directory = ''
afterAll(() => {
  if (directory) fs.rmSync(directory, {recursive: true, force: true})
})

it.skipIf(!available)('generates a timeline sprite from a 4096×2160 H.264 video', async () => {
  directory = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-dci-grid-'))
  const input = path.join(directory, 'dci.mp4')
  await runFfmpeg([
    '-f', 'lavfi', '-i', 'color=size=4096x2160:rate=1:duration=1',
    '-c:v', 'libx264', '-preset', 'ultrafast', '-pix_fmt', 'yuv420p', '-y', input,
  ])
  await expect(generateVideoGrid({input, output: '1.jpg', cols: 3, rows: 3, width: 480}, directory))
    .resolves.toEqual({output: '1.jpg'})
  const output = path.join(directory, 'media/videos/grids/1.jpg')
  expect(fs.statSync(output).size).toBeGreaterThan(0)
  const probe = await ffprobe(output)
  expect(probe.streams?.[0]).toMatchObject({width: 1440, height: 762})
}, 60_000)
