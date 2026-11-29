import {Readable} from 'stream'
import type {SFTPWrapper} from 'ssh2'

// ssh2's createReadStream keeps exactly one READ request in flight, so throughput is
// roughly chunk size / round-trip time (a few hundred KB/s over an intercontinental link).
// This stream pipelines several requests and still hands data to the consumer in order.
const DEFAULT_CHUNK_SIZE = 32 * 1024
const DEFAULT_CONCURRENCY = 64

type Pending = {length: number; data: Promise<Buffer>}
type Options = {chunkSize?: number; concurrency?: number}

function openHandle(sftp: SFTPWrapper, remote: string) {
  return new Promise<Buffer>((resolve, reject) => sftp.open(remote, 'r', (err, handle) => err ? reject(err) : resolve(handle)))
}

function readChunk(sftp: SFTPWrapper, handle: Buffer, position: number, length: number) {
  return new Promise<Buffer>((resolve, reject) => {
    const buffer = Buffer.allocUnsafe(length)
    let filled = 0
    const next = () => {
      sftp.read(handle, buffer, filled, length - filled, position + filled, (err, bytesRead) => {
        if (err) { reject(err); return }
        filled += bytesRead
        // A zero-byte or short answer means the file ended before the requested range did.
        if (filled === length || bytesRead === 0) resolve(buffer.subarray(0, filled))
        else next()
      })
    }
    next()
  })
}

/** Reads bytes [start, end] (end inclusive, like fs.createReadStream) with pipelined SFTP requests. */
export function createParallelSftpReadStream(sftp: SFTPWrapper, remote: string, start: number, end: number | undefined, options: Options = {}): Readable {
  const chunkSize = Math.max(1, options.chunkSize ?? DEFAULT_CHUNK_SIZE)
  const concurrency = Math.max(1, options.concurrency ?? DEFAULT_CONCURRENCY)
  const endExclusive = end === undefined ? Infinity : end + 1
  const queue: Pending[] = []
  let nextOffset = start
  let handle: Buffer | undefined
  let pumping = false
  let finished = false
  let released = false
  const opened = openHandle(sftp, remote)
  opened.catch(() => {})

  // Every path (EOF, error, consumer cancel) ends here; the handle is released exactly once.
  const release = (h: Buffer) => {
    if (released) return
    released = true
    handle = undefined
    try { sftp.close(h, () => {}) } catch { /* connection is already gone */ }
  }
  const closeHandle = () => { if (handle) release(handle) }

  const stream = new Readable({
    highWaterMark: chunkSize * 4,
    read() { void pump() },
    destroy(err, callback) {
      finished = true
      queue.length = 0
      // The open may still be in flight; release its handle once it resolves.
      if (!released) opened.then(release, () => {})
      callback(err)
    },
  })

  const fill = (h: Buffer) => {
    while (!finished && queue.length < concurrency && nextOffset < endExclusive) {
      const length = Math.min(chunkSize, endExclusive - nextOffset)
      const data = readChunk(sftp, h, nextOffset, length)
      // Reads queued behind a failed or short one are never awaited; keep them from surfacing as unhandled.
      data.catch(() => {})
      queue.push({length, data})
      nextOffset += length
    }
  }

  async function pump() {
    if (pumping || stream.destroyed) return
    pumping = true
    try {
      handle = await opened
      if (stream.destroyed) { closeHandle(); return }
      for (;;) {
        fill(handle)
        const head = queue.shift()
        if (!head) { finished = true; closeHandle(); stream.push(null); return }
        const chunk = await head.data
        if (stream.destroyed) return
        // Short chunk = end of file: later queued reads are past it, so drop them.
        if (chunk.length < head.length) { finished = true; queue.length = 0; if (chunk.length) stream.push(chunk); closeHandle(); stream.push(null); return }
        if (!stream.push(chunk)) return
      }
    } catch (err) {
      stream.destroy(err as Error)
    } finally { pumping = false }
  }

  return stream
}
