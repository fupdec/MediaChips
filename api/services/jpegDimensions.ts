import fs from 'fs/promises'

/**
 * Width/height from a JPEG's frame header without decoding: a few syscalls instead of a
 * sharp/libvips round trip. Returns null for anything it does not recognise; callers then
 * fall back to sharp.
 */

/** Start-of-frame markers carry the dimensions; C4 (DHT), C8 (JPG) and CC (DAC) do not. */
function isStartOfFrame(marker: number): boolean {
  return marker >= 0xc0 && marker <= 0xcf && marker !== 0xc4 && marker !== 0xc8 && marker !== 0xcc
}

export function parseJpegDimensionsFromBuffer(buffer: Buffer): {width: number; height: number} | null {
  if (buffer.length < 4 || buffer[0] !== 0xff || buffer[1] !== 0xd8) return null
  let offset = 2
  while (offset + 9 <= buffer.length) {
    if (buffer[offset] !== 0xff) return null
    const marker = buffer[offset + 1]
    if (marker === 0xff) { offset += 1; continue }
    if (marker === 0xd9 || marker === 0xda) return null
    const length = buffer.readUInt16BE(offset + 2)
    if (length < 2) return null
    if (isStartOfFrame(marker)) {
      const height = buffer.readUInt16BE(offset + 5)
      const width = buffer.readUInt16BE(offset + 7)
      return width > 0 && height > 0 ? {width, height} : null
    }
    offset += 2 + length
  }
  return null
}

/** Frame headers of generated thumbs and most photos sit well inside this. */
const HEAD_BYTES = 64 * 1024

/**
 * One read of the file head (a single pool-thread hop), parsed in memory. A frame header
 * beyond it (a huge EXIF/ICC block) yields null and the caller falls back to sharp.
 */
export async function readJpegDimensions(filePath: string): Promise<{width: number; height: number} | null> {
  let handle: fs.FileHandle | null = null
  try {
    handle = await fs.open(filePath, 'r')
    const head = Buffer.alloc(HEAD_BYTES)
    const {bytesRead} = await handle.read(head, 0, HEAD_BYTES, 0)
    return parseJpegDimensionsFromBuffer(head.subarray(0, bytesRead))
  } catch {
    return null
  } finally {
    await handle?.close().catch(() => {})
  }
}
