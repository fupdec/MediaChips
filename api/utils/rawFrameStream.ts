/**
 * Cuts a raw video byte stream (ffmpeg `-f rawvideo`) into whole frames.
 * Consuming with `for await` pauses the producer while a frame is being handled.
 */
export async function* readRawFrames(source: AsyncIterable<Buffer | string>, frameSize: number): AsyncGenerator<Buffer> {
  if (!Number.isInteger(frameSize) || frameSize <= 0) throw new Error('Invalid raw frame size')
  let frame = Buffer.allocUnsafe(frameSize)
  let filled = 0
  for await (const piece of source) {
    const chunk = typeof piece === 'string' ? Buffer.from(piece) : piece
    let offset = 0
    while (offset < chunk.length) {
      const copied = chunk.copy(frame, filled, offset, Math.min(chunk.length, offset + frameSize - filled))
      filled += copied
      offset += copied
      if (filled === frameSize) {
        yield frame
        frame = Buffer.allocUnsafe(frameSize)
        filled = 0
      }
    }
  }
  if (filled > 0) throw new Error(`Video stream ended inside a frame (${filled} of ${frameSize} bytes)`)
}
