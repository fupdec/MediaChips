/** @vitest-environment node */
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterAll, beforeAll, describe, expect, it} from 'vitest'
import {ffprobePlayability, runFfmpeg} from './ffmpeg'
import {getFfmpegPath, getFfprobePath} from './ffmpegPaths'
import {resolveSphericalVrMode} from './sphericalVideo'

const available = fs.existsSync(getFfmpegPath()) && fs.existsSync(getFfprobePath())

const u32 = (...values: number[]) => {
  const buffer = Buffer.alloc(values.length * 4)
  values.forEach((value, index) => buffer.writeUInt32BE(value, index * 4))
  return buffer
}
const box = (type: string, ...parts: Buffer[]) => {
  const body = Buffer.concat(parts)
  return Buffer.concat([u32(body.length + 8), Buffer.from(type, 'latin1'), body])
}

/** Adds the Spherical Video V2 boxes cameras write; FFmpeg has no option for them. `moov` must be last. */
function addSphericalBoxes(input: Buffer, stereo: number, crop: number): Buffer {
  const boxes = Buffer.concat([
    box('st3d', u32(0), Buffer.from([stereo])),
    box('sv3d',
      box('svhd', u32(0), Buffer.from('test\0')),
      box('proj', box('prhd', u32(0, 0, 0, 0)), box('equi', u32(0, 0, 0, crop, crop)))),
  ])
  const output = Buffer.from(input)
  let start = 0
  let end = output.length
  for (const [type, header] of [['moov', 0], ['trak', 0], ['mdia', 0], ['minf', 0], ['stbl', 0], ['stsd', 8], ['avc1', 78]] as const) {
    while (output.toString('latin1', start + 4, start + 8) !== type) {
      start += output.readUInt32BE(start)
      if (start >= end) throw new Error(`No ${type} box`)
    }
    const size = output.readUInt32BE(start)
    output.writeUInt32BE(size + boxes.length, start)
    end = start + size
    start += 8 + header
  }
  return Buffer.concat([output.subarray(0, end), boxes, output.subarray(end)])
}

describe.skipIf(!available)('VR metadata of real files', () => {
  let directory = ''
  const file = (name: string) => path.join(directory, name)
  beforeAll(async () => {
    directory = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-spherical-'))
    await runFfmpeg(['-f', 'lavfi', '-i', 'testsrc=size=640x320:rate=5:duration=1', '-c:v', 'libx264',
      '-preset', 'ultrafast', '-pix_fmt', 'yuv420p', '-y', file('flat.mp4')])
    const flat = fs.readFileSync(file('flat.mp4'))
    fs.writeFileSync(file('180.mp4'), addSphericalBoxes(flat, 2, 0x3fffffff))
    fs.writeFileSync(file('360.mp4'), addSphericalBoxes(flat, 1, 0))
  }, 60_000)
  afterAll(() => fs.rmSync(directory, {recursive: true, force: true}))

  it.each([['flat', null], ['180', '180-sbs'], ['360', '360-tb']])('%s.mp4 -> %s', async (name, mode) => {
    const {streams} = await ffprobePlayability(file(`${name}.mp4`))
    expect(streams[0].codec_name).toBe('h264')
    expect(resolveSphericalVrMode(streams[0])).toBe(mode)
  })
})
