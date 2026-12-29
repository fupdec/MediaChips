import fs from 'fs'
import {writeFileAtomically} from './safeFileReplace'
import {isAnamorphicRatio} from '../utils/ffprobeMath'

/**
 * Pixel aspect ratio from a JFIF header, or null when the picture has square pixels.
 * FFmpeg stores the source pixel shape there (units = 0), but browsers ignore it, so frames
 * that older versions took from anamorphic video look squeezed. The mark also tells
 * those frames apart from pictures the user uploaded.
 */
export function readJfifPixelAspect(header: Buffer): number | null {
  if (header.length < 18 || header.readUInt32BE(0) !== 0xffd8ffe0) return null
  if (header.toString('latin1', 6, 11) !== 'JFIF\0' || header[13] !== 0) return null
  const x = header.readUInt16BE(14), y = header.readUInt16BE(16)
  if (!x || !y) return null
  return isAnamorphicRatio(x / y) ? x / y : null
}

/** Stretches a squeezed frame in place, which keeps the moment the user picked. */
export async function repairSqueezedThumb(filePath: string): Promise<boolean> {
  let header: Buffer
  try {
    const file = await fs.promises.open(filePath, 'r')
    try {
      header = Buffer.alloc(18)
      const {bytesRead} = await file.read(header, 0, 18, 0)
      header = header.subarray(0, bytesRead)
    } finally { await file.close() }
  } catch {
    return false
  }
  const pixelAspect = readJfifPixelAspect(header)
  if (pixelAspect == null) return false

  const {default: sharp} = await import('sharp')
  // A buffer keeps the file closed, so Windows can replace it.
  const source = await fs.promises.readFile(filePath)
  const {width, height} = await sharp(source).metadata()
  if (!width || !height) return false
  // FFmpeg's -q:v scale does not apply to sharp; 90 avoids visible loss on the second encode.
  const output = await sharp(source)
    .resize(Math.max(1, Math.round(width * pixelAspect)), height, {fit: 'fill'})
    .jpeg({quality: 90})
    .toBuffer()
  await writeFileAtomically(filePath, (tempPath) => fs.promises.writeFile(tempPath, output))
  return true
}
