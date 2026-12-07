import path from 'path'
import {Transform, type Readable} from 'stream'
import {READ_SOURCE_CAPABILITIES} from '../../../shared/mediaSources'
import {mediaFileContentType} from '../../../shared/mediaFormats'
import {normalizeNasRelativePath, type NasTransport, type NasFile} from '../nas/transport'
import {NasError} from '../nas/errors'
import {nasFileVersion, type SourceWriteAdapter, type SourceObject} from './adapter'
import {sourceOperation, sourceStream} from './cancellation'
import {parseSourceRange} from './range'

const object = (resourceKey: string, file: NasFile): SourceObject => ({
  ...file, resourceKey, name: path.posix.basename(resourceKey), version: nasFileVersion(file),
  contentType: mediaFileContentType(resourceKey) || 'application/octet-stream',
})

/**
 * The last `stat` per transport. Callers stat a file and read it at once (a playback Range request, a fingerprint
 * sample); over WebDAV each stat is a PROPFIND round trip of a few hundred ms. `read` reuses a stat of the same file
 * taken just before, once, so a later `stat` (callers compare the version after reading) still asks the server.
 */
const recentStats = new WeakMap<NasTransport, {key: string; file: SourceObject; at: number}>()
const RECENT_STAT_MS = 2_000

/** Owns one NAS session. Only reads already implemented by the transport are advertised. */
export function createNasSourceAdapter(transport: NasTransport): SourceWriteAdapter {
  const run = <T>(action: () => Promise<T>, signal?: AbortSignal) => sourceOperation(action, signal, () => transport.close())
  const write = async (key: string, input: import('stream').Readable, size: number, offset: number, progress: (bytes: number) => void, signal?: AbortSignal) => {
    let bytes = 0
    const counter = new Transform({transform(chunk: Buffer, _encoding, callback) {
      bytes += chunk.length; progress(bytes)
      callback(bytes + offset > size ? new NasError('size_mismatch', 'Upload size changed.', 409) : null, chunk)
    }})
    input.on('error', err => counter.destroy(err))
    counter.on('error', () => {})
    try {
      await run(() => offset ? transport.resumeWrite!(normalizeNasRelativePath(key), input.pipe(counter), size, offset)
        : transport.write!(normalizeNasRelativePath(key), input.pipe(counter), size), signal)
      if (bytes + offset !== size) throw new NasError('size_mismatch', 'Upload was incomplete.', 409)
    } finally { input.destroy(); counter.destroy() }
  }
  return {
    provider: 'nas', capabilities: {...READ_SOURCE_CAPABILITIES, move: !!transport.move, delete: !!transport.remove},
    mkdir: transport.mkdir ? async (key, signal) => run(() => transport.mkdir!(normalizeNasRelativePath(key)), signal) : undefined,
    move: transport.move ? async (from, to, signal) => run(() => transport.move!(normalizeNasRelativePath(from), normalizeNasRelativePath(to)), signal) : undefined,
    remove: transport.remove ? async (key, signal) => run(() => transport.remove!(normalizeNasRelativePath(key)), signal) : undefined,
    write: transport.write ? (key, input, size, progress, signal) => write(key, input, size, 0, progress, signal) : undefined,
    resumeWrite: transport.resumeWrite ? (key, input, size, offset, progress, signal) => write(key, input, size, offset, progress, signal) : undefined,
    async list(key, pageToken, signal) {
      const offset = pageToken === undefined ? 0 : Number(pageToken)
      if (!Number.isSafeInteger(offset) || offset < 0 || (pageToken !== undefined && String(offset) !== pageToken)) {
        throw new NasError('invalid_page', 'Invalid directory continuation.', 400)
      }
      const entries = (await run(() => transport.list(normalizeNasRelativePath(key)), signal))
        .sort((a, b) => Number(b.isDirectory) - Number(a.isDirectory) || a.name.localeCompare(b.name))
      const end = offset + 5000
      return {entries: entries.slice(offset, end).map(entry => object(entry.path, entry)),
        nextPageToken: entries.length > end ? String(end) : undefined}
    },
    async stat(key, signal) {
      key = normalizeNasRelativePath(key)
      const file = object(key, await run(() => transport.stat(key), signal))
      recentStats.set(transport, {key, file, at: Date.now()})
      return file
    },
    async read(key, rangeHeader, signal) {
      key = normalizeNasRelativePath(key)
      const recent = recentStats.get(transport)
      recentStats.delete(transport)
      const file = recent && recent.key === key && Date.now() - recent.at < RECENT_STAT_MS ? recent.file : await this.stat(key, signal)
      recentStats.delete(transport)
      if (file.isDirectory) throw new NasError('invalid_file', 'Select a file.', 400)
      const range = parseSourceRange(rangeHeader, file.size)
      if (!range) throw new NasError('invalid_range', 'Invalid byte range.', 416)
      const body = sourceStream(await run(() => transport.read(key, range.start, range.end), signal), signal)
      return {status: range.partial ? 206 : 200, body, headers: {
        'content-type': file.contentType, 'content-length': String(range.end - range.start + 1),
        'accept-ranges': 'bytes',
        'content-range': range.partial ? `bytes ${range.start}-${range.end}/${file.size}` : undefined,
      }}
    },
    close() { transport.close() },
  }
}

/**
 * An adapter over a pooled connection. `close()` hands the connection back instead of closing it, unless an
 * operation was cancelled (the transport got closed) or failed below the NAS error layer. Streams still open at
 * that point are destroyed, as closing the connection would have done.
 */
export function createPooledNasSourceAdapter(transport: NasTransport, release: (transport: NasTransport, reusable: boolean) => void): SourceWriteAdapter {
  let reusable = true, released = false
  const streams = new Set<Readable>()
  const guard = <T>(action: () => Promise<T>) => action().catch((err: unknown) => {
    if (!(err instanceof NasError)) reusable = false
    throw err
  })
  const optional = <K extends 'mkdir' | 'write' | 'resumeWrite' | 'move' | 'remove'>(name: K) => {
    const method = transport[name] as ((...args: any[]) => Promise<void>) | undefined
    return method ? ((...args: any[]) => guard(() => method.apply(transport, args))) as NasTransport[K] : undefined
  }
  const guarded: NasTransport = {
    list: key => guard(() => transport.list(key)),
    stat: key => guard(() => transport.stat(key)),
    read: (key, start, end) => guard(async () => {
      const stream = await transport.read(key, start, end)
      streams.add(stream)
      const forget = () => streams.delete(stream)
      stream.once('close', forget)
      stream.once('end', forget)
      return stream
    }),
    mkdir: optional('mkdir'), write: optional('write'), resumeWrite: optional('resumeWrite'),
    move: optional('move'), remove: optional('remove'),
    close() { reusable = false; transport.close() },
    isOpen: () => transport.isOpen?.() !== false,
  }
  const adapter = createNasSourceAdapter(guarded)
  adapter.close = () => {
    if (released) return
    released = true
    for (const stream of streams) stream.destroy()
    streams.clear()
    release(transport, reusable)
  }
  return adapter
}
