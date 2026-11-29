import {describe, expect, it} from 'vitest'
import type {SFTPWrapper} from 'ssh2'
import {createParallelSftpReadStream} from './sftpParallelRead'

const file = Buffer.from(Array.from({length: 1000}, (_, i) => i % 251))

function fakeSftp(options: {shortReads?: boolean; failAt?: number} = {}) {
  let inFlight = 0
  let maxInFlight = 0
  let closed = 0
  const positions: number[] = []
  const sftp = {
    open: (_remote: string, _flags: string, cb: (err: Error | undefined, handle: Buffer) => void) => setTimeout(() => cb(undefined, Buffer.from('h')), 1),
    read: (_h: Buffer, buf: Buffer, off: number, len: number, position: number, cb: (err: Error | undefined, n: number) => void) => {
      positions.push(position)
      inFlight++; maxInFlight = Math.max(maxInFlight, inFlight)
      // Later requests answer sooner, so in-order delivery has to come from the stream.
      setTimeout(() => {
        inFlight--
        if (position === options.failAt) { cb(new Error('boom'), 0); return }
        const give = options.shortReads ? Math.max(1, Math.floor(len / 2)) : len
        const slice = file.subarray(position, Math.min(position + give, file.length))
        slice.copy(buf, off)
        cb(undefined, slice.length)
      }, Math.max(1, 20 - positions.length))
    },
    close: (_h: Buffer, cb: () => void) => { closed++; cb() },
  }
  return {sftp: sftp as unknown as SFTPWrapper, stats: () => ({maxInFlight, closed, positions})}
}

async function collect(stream: AsyncIterable<Buffer>) {
  const parts: Buffer[] = []
  for await (const chunk of stream) parts.push(Buffer.from(chunk))
  return Buffer.concat(parts)
}

describe('createParallelSftpReadStream', () => {
  it('delivers an inclusive range in order while keeping several requests in flight', async () => {
    const {sftp, stats} = fakeSftp()
    const result = await collect(createParallelSftpReadStream(sftp, '/f', 10, 899, {chunkSize: 64, concurrency: 8}))
    expect(result).toEqual(file.subarray(10, 900))
    expect(stats().maxInFlight).toBeGreaterThan(1)
    expect(stats().maxInFlight).toBeLessThanOrEqual(8)
    expect(stats().closed).toBe(1)
  })

  it('reads to the end of the file when no end is given and stops at a short file', async () => {
    const {sftp} = fakeSftp()
    expect(await collect(createParallelSftpReadStream(sftp, '/f', 100, undefined, {chunkSize: 64, concurrency: 4}))).toEqual(file.subarray(100))
    expect(await collect(createParallelSftpReadStream(sftp, '/f', 950, 5000, {chunkSize: 64, concurrency: 4}))).toEqual(file.subarray(950))
    expect(await collect(createParallelSftpReadStream(sftp, '/f', 1000, 2000, {chunkSize: 64}))).toEqual(Buffer.alloc(0))
  })

  it('completes chunks the server answers only partly', async () => {
    const {sftp} = fakeSftp({shortReads: true})
    expect(await collect(createParallelSftpReadStream(sftp, '/f', 0, 999, {chunkSize: 100, concurrency: 5}))).toEqual(file)
  })

  it('surfaces a failed read as a stream error and releases the handle', async () => {
    const {sftp, stats} = fakeSftp({failAt: 128})
    await expect(collect(createParallelSftpReadStream(sftp, '/f', 0, 999, {chunkSize: 64, concurrency: 4}))).rejects.toThrow('boom')
    expect(stats().closed).toBe(1)
  })

  it('stops requesting data and closes the handle when the consumer destroys the stream', async () => {
    const {sftp, stats} = fakeSftp()
    const stream = createParallelSftpReadStream(sftp, '/f', 0, 999, {chunkSize: 10, concurrency: 4})
    for await (const _chunk of stream) break
    await new Promise(resolve => setTimeout(resolve, 60))
    expect(stats().positions.length).toBeLessThan(100)
    expect(stats().closed).toBe(1)
  })
})
