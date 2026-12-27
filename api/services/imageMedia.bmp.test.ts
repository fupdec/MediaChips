/**
 * @vitest-environment node
 */
import fs from 'fs'
import os from 'os'
import path from 'path'
import sharp from 'sharp'
import {afterAll, beforeAll, describe, expect, it, vi} from 'vitest'
import {
  createImageThumb,
  createImageThumbFromBuffer,
  cropAndSaveImage,
  getImageMetadata,
  getImageMetadataFromBuffer,
  processAndSaveImage,
} from './imageMedia'

const WIDTH = 800
const HEIGHT = 600

/** Uncompressed 24-bit bottom-up BMP, the most common kind. */
function encodeBmp(rgb: Buffer, width: number, height: number): Buffer {
  const stride = Math.ceil(width * 3 / 4) * 4
  const out = Buffer.alloc(54 + stride * height)
  out.write('BM', 0, 'latin1')
  out.writeUInt32LE(out.length, 2)
  out.writeUInt32LE(54, 10)
  out.writeUInt32LE(40, 14)
  out.writeInt32LE(width, 18)
  out.writeInt32LE(height, 22)
  out.writeUInt16LE(1, 26)
  out.writeUInt16LE(24, 28)
  out.writeUInt32LE(stride * height, 34)
  for (let y = 0; y < height; y += 1) {
    for (let x = 0; x < width; x += 1) {
      const from = (y * width + x) * 3
      const to = 54 + (height - 1 - y) * stride + x * 3
      out[to] = rgb[from + 2]
      out[to + 1] = rgb[from + 1]
      out[to + 2] = rgb[from]
    }
  }
  return out
}

/** Four colored quarters under fine detail, so flips, swapped channels and bad scaling all show. */
function samplePixels(): Buffer {
  const quarters = [[200, 40, 40], [40, 200, 40], [40, 40, 200], [200, 200, 40]]
  const rgb = Buffer.alloc(WIDTH * HEIGHT * 3)
  for (let y = 0; y < HEIGHT; y += 1) {
    for (let x = 0; x < WIDTH; x += 1) {
      const color = quarters[(y < HEIGHT / 2 ? 0 : 2) + (x < WIDTH / 2 ? 0 : 1)]
      const detail = Math.round(25 * Math.sin(x / 5) * Math.cos(y / 7))
      for (let c = 0; c < 3; c += 1) rgb[(y * WIDTH + x) * 3 + c] = color[c] + detail
    }
  }
  return rgb
}

async function meanDifference(a: string, b: string): Promise<number> {
  const [left, right] = await Promise.all([a, b].map((file) => sharp(file).raw().toBuffer({resolveWithObject: true})))
  expect([left.info.width, left.info.height]).toEqual([right.info.width, right.info.height])
  let sum = 0
  for (let i = 0; i < left.data.length; i += 1) sum += Math.abs(left.data[i] - right.data[i])
  return sum / left.data.length
}

describe('imageMedia BMP sources', () => {
  let tmpDir = ''
  let bmpPath = ''
  let bmp: Buffer
  let png: Buffer

  beforeAll(async () => {
    tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-image-bmp-'))
    const rgb = samplePixels()
    bmp = encodeBmp(rgb, WIDTH, HEIGHT)
    png = await sharp(rgb, {raw: {width: WIDTH, height: HEIGHT, channels: 3}}).png().toBuffer()
    bmpPath = path.join(tmpDir, 'sample.bmp')
    fs.writeFileSync(bmpPath, bmp)
  })

  afterAll(() => {
    if (tmpDir) fs.rmSync(tmpDir, {recursive: true, force: true})
  })

  // When this fails, sharp has learned BMP: drop withBmpFallback and the bmp-ts dependency.
  it('still needs bmp-ts because sharp cannot open BMP', async () => {
    await expect(sharp(bmp).metadata()).rejects.toThrow()
  })

  it('reads metadata from a path and a buffer', async () => {
    const expected = {width: WIDTH, height: HEIGHT, orientation: 1}
    expect(await getImageMetadata(bmpPath)).toEqual(expected)
    expect(await getImageMetadataFromBuffer(bmp)).toEqual(expected)
  })

  it('makes the same thumb as from a PNG with the same pixels', async () => {
    const reference = await createImageThumbFromBuffer(png, 'png', tmpDir)
    const fromPath = await createImageThumb(bmpPath, 'path', tmpDir)
    const fromBuffer = await createImageThumbFromBuffer(bmp, 'buffer', tmpDir)

    expect((await sharp(fromPath).metadata()).format).toBe('jpeg')
    expect((await sharp(fromPath).metadata()).height).toBe(320)
    expect(await meanDifference(fromPath, reference)).toBeLessThan(1)
    expect(await meanDifference(fromBuffer, reference)).toBeLessThan(1)
  })

  it('crops and resizes the same way as a PNG', async () => {
    const save = async (name: string, buffer: Buffer) => {
      const sized = await processAndSaveImage({
        buffer,
        outputPath: path.join(tmpDir, `${name}-sized.jpg`),
        sizes: {width: 200, height: 200},
      })
      const cropped = await cropAndSaveImage({
        buffer,
        outputPath: path.join(tmpDir, `${name}-cropped.jpg`),
        rect: {x: 300, y: 100, w: 400, h: 300},
        size: {width: 200, height: 150},
      })
      return {sized, cropped}
    }
    const actual = await save('bmp', bmp)
    const reference = await save('png', png)
    expect(await meanDifference(actual.sized, reference.sized)).toBeLessThan(1)
    expect(await meanDifference(actual.cropped, reference.cropped)).toBeLessThan(1)
  })
})

describe('imageMedia edge cases', () => {
  let tmpDir = ''

  beforeAll(() => {
    tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-image-edge-'))
  })

  afterAll(() => {
    if (tmpDir) fs.rmSync(tmpDir, {recursive: true, force: true})
  })

  it('makes a still thumb from the first frame of an animated GIF', async () => {
    const frames = Buffer.concat([
      Buffer.alloc(64 * 64 * 3, Buffer.from([220, 30, 30])),
      Buffer.alloc(64 * 64 * 3, Buffer.from([30, 30, 220])),
    ])
    const gif = await sharp(frames, {raw: {width: 64, height: 128, channels: 3, pageHeight: 64}}).gif().toBuffer()
    expect((await sharp(gif, {animated: true}).metadata()).pages).toBe(2)

    const thumb = await createImageThumbFromBuffer(gif, 'gif', tmpDir)
    const {data, info} = await sharp(thumb).raw().toBuffer({resolveWithObject: true})
    expect([info.width, info.height]).toEqual([64, 64])
    expect(data[0]).toBeGreaterThan(180)
    expect(data[2]).toBeLessThan(80)
  })

  it('clamps a crop that reaches past the image', async () => {
    const buffer = await sharp({create: {width: 100, height: 80, channels: 3, background: '#335577'}}).png().toBuffer()
    const out = await cropAndSaveImage({
      buffer,
      outputPath: path.join(tmpDir, 'clamped.jpg'),
      rect: {x: 50, y: 40, w: 51, h: 41},
      size: {width: 51, height: 41},
    })
    const meta = await sharp(out).metadata()
    expect([meta.width, meta.height]).toEqual([50, 40])
  })

  it('reports files that are not images', async () => {
    const log = vi.spyOn(console, 'error').mockImplementation(() => undefined)
    const garbage = Buffer.from('not an image')
    await expect(createImageThumbFromBuffer(garbage, 'bad', tmpDir)).rejects.toThrow()
    expect(await getImageMetadataFromBuffer(garbage)).toBeNull()
    log.mockRestore()
  })
})
