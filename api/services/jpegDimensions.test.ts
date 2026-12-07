/**
 * @vitest-environment node
 */
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterAll, beforeAll, describe, expect, it} from 'vitest'
import {parseJpegDimensionsFromBuffer, readJpegDimensions} from './jpegDimensions'

let tmpDir = ''

async function jpeg(width: number, height: number, options: {progressive?: boolean; exif?: boolean} = {}) {
  const {default: sharp} = await import('sharp')
  let pipeline = sharp({create: {width, height, channels: 3, background: {r: 10, g: 20, b: 30}}})
  if (options.exif) {
    // A large EXIF block before the frame header must be skipped, not misread.
    pipeline = pipeline.withExif({IFD0: {ImageDescription: 'x'.repeat(30_000), Orientation: '6'}})
  }
  return pipeline.jpeg({progressive: options.progressive}).toBuffer()
}

beforeAll(() => {
  tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-jpeg-dims-'))
})

afterAll(() => {
  fs.rmSync(tmpDir, {recursive: true, force: true})
})

describe('jpegDimensions', () => {
  it.each([
    ['baseline', {}],
    ['progressive', {progressive: true}],
    ['with a large EXIF block', {exif: true}],
  ])('reads the stored size of a %s JPEG from file and buffer', async (_label, options) => {
    const buffer = await jpeg(569, 320, options)
    const file = path.join(tmpDir, `a-${_label}.jpg`)
    fs.writeFileSync(file, buffer)
    expect(await readJpegDimensions(file)).toEqual({width: 569, height: 320})
    expect(parseJpegDimensionsFromBuffer(buffer)).toEqual({width: 569, height: 320})
  })

  it('returns null for non-JPEG, truncated and missing files', async () => {
    const {default: sharp} = await import('sharp')
    const png = await sharp({create: {width: 4, height: 4, channels: 3, background: '#000'}}).png().toBuffer()
    const pngFile = path.join(tmpDir, 'p.jpg')
    fs.writeFileSync(pngFile, png)
    expect(await readJpegDimensions(pngFile)).toBeNull()
    expect(parseJpegDimensionsFromBuffer(png)).toBeNull()

    const truncated = (await jpeg(100, 50)).subarray(0, 20)
    const truncatedFile = path.join(tmpDir, 't.jpg')
    fs.writeFileSync(truncatedFile, truncated)
    expect(await readJpegDimensions(truncatedFile)).toBeNull()
    expect(parseJpegDimensionsFromBuffer(truncated)).toBeNull()

    expect(await readJpegDimensions(path.join(tmpDir, 'missing.jpg'))).toBeNull()
  })
})
