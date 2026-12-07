/**
 * @vitest-environment node
 */
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterAll, beforeAll, describe, expect, it} from 'vitest'
import {
  createImageThumb,
  createImageThumbFromBuffer,
  getImageMetadata,
  processAndSaveImage,
  resizeImageToMaxEdge,
} from './imageMedia'

async function writeTestPng(filePath: string, width = 640, height = 480) {
  const {default: sharp} = await import('sharp')
  await sharp({
    create: {
      width,
      height,
      channels: 3,
      background: {r: 40, g: 120, b: 200},
    },
  }).png().toFile(filePath)
}

describe('imageMedia thumbs (sharp-first)', () => {
  let tmpDir = ''
  let dbPath = ''
  let samplePng = ''

  beforeAll(async () => {
    tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-image-thumb-'))
    dbPath = tmpDir
    samplePng = path.join(tmpDir, 'sample.png')
    await writeTestPng(samplePng)
  })

  afterAll(() => {
    if (tmpDir) fs.rmSync(tmpDir, {recursive: true, force: true})
  })

  it('writes a jpeg thumb from a file path', async () => {
    const out = await createImageThumb(samplePng, 101, dbPath)
    expect(out.endsWith(`${path.sep}101.jpg`) || out.endsWith('/101.jpg')).toBe(true)
    expect(fs.existsSync(out)).toBe(true)
    expect(fs.statSync(out).size).toBeGreaterThan(200)

    const {default: sharp} = await import('sharp')
    const meta = await sharp(out).metadata()
    expect(meta.format).toBe('jpeg')
    expect(meta.height).toBeLessThanOrEqual(320)
  })

  it('writes a jpeg thumb from a buffer', async () => {
    const buffer = fs.readFileSync(samplePng)
    const out = await createImageThumbFromBuffer(buffer, 202, dbPath)
    expect(fs.existsSync(out)).toBe(true)
    expect(fs.statSync(out).size).toBeGreaterThan(200)
  })

  it('reads metadata via sharp without jimp', async () => {
    const meta = await getImageMetadata(samplePng)
    expect(meta).toEqual({
      width: 640,
      height: 480,
      orientation: 1,
    })
  })

  it('resizeImageToMaxEdge downscales and skips small sources', async () => {
    const skipped = await resizeImageToMaxEdge(samplePng, 2048)
    expect(skipped).toBeNull()

    const largePng = path.join(tmpDir, 'large.png')
    await writeTestPng(largePng, 4000, 2000)
    const resized = await resizeImageToMaxEdge(largePng, 1000)
    expect(resized).not.toBeNull()
    expect(resized!.width).toBeLessThanOrEqual(1000)
    expect(resized!.height).toBeLessThanOrEqual(1000)
    expect(resized!.buffer.length).toBeGreaterThan(200)
  })

  it('resizeImageToMaxEdge serves sources just above the limit as-is', async () => {
    // Generated video thumbs are 320 px high (~569 px wide); cards ask for 480 px.
    const videoThumb = path.join(tmpDir, 'video-thumb.png')
    await writeTestPng(videoThumb, 569, 320)
    expect(await resizeImageToMaxEdge(videoThumb, 480)).toBeNull()

    const wellAbove = path.join(tmpDir, 'well-above.png')
    await writeTestPng(wellAbove, 1280, 720)
    const resized = await resizeImageToMaxEdge(wellAbove, 480)
    expect(resized).not.toBeNull()
    expect(resized!.width).toBe(480)
    expect(resized!.height).toBe(270)
  })

  it('resizeImageToMaxEdge answers JPEGs from the frame header the same way as sharp', async () => {
    const {default: sharp} = await import('sharp')
    const make = (width: number, height: number) =>
      sharp({create: {width, height, channels: 3, background: '#335'}}).jpeg().toBuffer()

    const narrow = path.join(tmpDir, 'narrow-thumb.jpg')
    fs.writeFileSync(narrow, await make(569, 320))
    expect(await resizeImageToMaxEdge(narrow, 480)).toBeNull()
    expect(await resizeImageToMaxEdge(await make(569, 320), 480)).toBeNull()

    const wide = path.join(tmpDir, 'wide-thumb.jpg')
    fs.writeFileSync(wide, await make(1000, 320))
    const resized = await resizeImageToMaxEdge(wide, 480)
    expect(resized?.width).toBe(480)
    const resizedBuffer = await resizeImageToMaxEdge(await make(1000, 320), 480)
    expect(resizedBuffer?.width).toBe(480)
  })

  it('processAndSaveImage crops and resizes with sharp', async () => {
    const buffer = fs.readFileSync(samplePng)
    const out = path.join(tmpDir, 'processed.jpg')
    await processAndSaveImage({
      buffer,
      outputPath: out,
      sizes: {width: 100, height: 100},
    })
    expect(fs.existsSync(out)).toBe(true)
    const {default: sharp} = await import('sharp')
    const meta = await sharp(out).metadata()
    expect(meta.width).toBe(100)
    expect(meta.height).toBe(100)
  })

  it('processAndSaveImage overwrites an existing thumb without leaving .tmp files', async () => {
    const buffer = fs.readFileSync(samplePng)
    const out = path.join(tmpDir, 'overwrite.jpg')
    fs.writeFileSync(out, 'stale')

    await processAndSaveImage({
      buffer,
      outputPath: out,
      sizes: {width: 80, height: 80},
    })

    expect(fs.statSync(out).size).toBeGreaterThan(50)
    expect(fs.readdirSync(tmpDir).filter((name) => name.endsWith('.tmp'))).toEqual([])
  })
})
