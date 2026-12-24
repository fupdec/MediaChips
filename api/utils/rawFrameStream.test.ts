import {describe, expect, it} from 'vitest'
import {readRawFrames} from './rawFrameStream'

async function* chunks(...parts: number[][]) {
  for (const part of parts) yield Buffer.from(part)
}

async function collect(source: AsyncIterable<Buffer>, frameSize: number) {
  const frames: number[][] = []
  for await (const frame of readRawFrames(source, frameSize)) frames.push([...frame])
  return frames
}

describe('readRawFrames', () => {
  it('joins frames split across chunks and splits chunks holding several frames', async () => {
    expect(await collect(chunks([1, 2], [3, 4, 5, 6, 7], [8, 9]), 3)).toEqual([[1, 2, 3], [4, 5, 6], [7, 8, 9]])
  })

  it('does not reuse the buffer of a yielded frame', async () => {
    const frames: Buffer[] = []
    for await (const frame of readRawFrames(chunks([1, 2, 3, 4]), 2)) frames.push(frame)
    expect(frames.map((frame) => [...frame])).toEqual([[1, 2], [3, 4]])
  })

  it('rejects a truncated last frame', async () => {
    await expect(collect(chunks([1, 2, 3]), 2)).rejects.toThrow('ended inside a frame')
  })
})
