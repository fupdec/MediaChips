import {PassThrough} from 'stream'
import {afterEach, describe, expect, it, vi} from 'vitest'
import {createNasConnectionPool} from './connectionPool'
import {NasError} from './errors'
import type {NasTransport} from './transport'
import {createPooledNasSourceAdapter} from '../mediaSources/nasAdapter'

const fakeTransport = () => {
  let open = true
  const transport = {
    list: vi.fn(async () => []),
    stat: vi.fn(async () => ({size: 10, isDirectory: false, modifiedAt: 1})),
    read: vi.fn(async () => new PassThrough()),
    close: vi.fn(() => { open = false }),
    isOpen: () => open,
    drop() { open = false },
  }
  return transport satisfies NasTransport & {drop(): void}
}

describe('NAS connection pool', () => {
  afterEach(() => { vi.useRealTimers() })

  it('reuses an idle connection for the same settings only', async () => {
    const pool = createNasConnectionPool()
    const first = fakeTransport()
    const opened = await pool.open('nas', 'a', async () => first)
    pool.release(opened, true)
    expect(pool.take('nas', 'other-settings')).toBeUndefined()
    expect(first.close).toHaveBeenCalled()
    const second = fakeTransport()
    pool.release(await pool.open('nas', 'a', async () => second), true)
    expect(pool.take('nas', 'a')).toBe(second)
    expect(pool.idleCount('nas')).toBe(0)
  })

  it('skips idle connections the NAS already closed', async () => {
    const pool = createNasConnectionPool()
    const transport = fakeTransport()
    pool.release(await pool.open('nas', 'a', async () => transport), true)
    transport.drop()
    expect(pool.take('nas', 'a')).toBeUndefined()
  })

  it('closes connections that are not reusable, over the idle limit or from before invalidation', async () => {
    const pool = createNasConnectionPool({maxIdle: 1})
    const broken = fakeTransport(), kept = fakeTransport(), extra = fakeTransport(), stale = fakeTransport()
    pool.release(await pool.open('nas', 'a', async () => broken), false)
    expect(broken.close).toHaveBeenCalled()
    pool.release(await pool.open('nas', 'a', async () => kept), true)
    pool.release(await pool.open('nas', 'a', async () => extra), true)
    expect(extra.close).toHaveBeenCalled()
    const inUse = await pool.open('nas', 'a', async () => stale)
    pool.invalidate('nas')
    expect(kept.close).toHaveBeenCalled()
    pool.release(inUse, true)
    expect(stale.close).toHaveBeenCalled()
    expect(pool.idleCount('nas')).toBe(0)
  })

  it('closes idle connections after the idle timeout', async () => {
    vi.useFakeTimers()
    const pool = createNasConnectionPool({idleMs: 1000})
    const transport = fakeTransport()
    pool.release(await pool.open('nas', 'a', async () => transport), true)
    vi.advanceTimersByTime(1001)
    expect(transport.close).toHaveBeenCalled()
    expect(pool.idleCount('nas')).toBe(0)
  })

  it('cancels only a pending handshake with the request signal', async () => {
    const pool = createNasConnectionPool()
    const request = new AbortController()
    let life: AbortSignal | undefined
    const transport = await pool.open('nas', 'a', async signal => { life = signal; return fakeTransport() }, request.signal)
    request.abort()
    expect(life?.aborted).toBe(false)
    pool.close(transport)
    expect(life?.aborted).toBe(true)
  })
})

describe('pooled NAS source adapter', () => {
  it('hands a healthy connection back once', async () => {
    const transport = fakeTransport()
    const release = vi.fn()
    const adapter = createPooledNasSourceAdapter(transport, release)
    await adapter.stat('a.mp4')
    adapter.close(); adapter.close()
    expect(release).toHaveBeenCalledTimes(1)
    expect(release).toHaveBeenCalledWith(transport, true)
    expect(transport.close).not.toHaveBeenCalled()
  })

  it('keeps the connection after a NAS-level error but not after a transport failure', async () => {
    const nasLevel = fakeTransport()
    nasLevel.stat.mockRejectedValueOnce(new NasError('outside_root', 'outside', 403))
    const release = vi.fn()
    const first = createPooledNasSourceAdapter(nasLevel, release)
    await expect(first.stat('a.mp4')).rejects.toMatchObject({code: 'outside_root'})
    first.close()
    expect(release).toHaveBeenLastCalledWith(nasLevel, true)

    const failing = fakeTransport()
    failing.stat.mockRejectedValueOnce(new Error('No response from server'))
    const second = createPooledNasSourceAdapter(failing, release)
    await expect(second.stat('a.mp4')).rejects.toThrow()
    second.close()
    expect(release).toHaveBeenLastCalledWith(failing, false)
  })

  it('does not reuse a connection closed by a cancelled operation', async () => {
    const transport = fakeTransport()
    transport.stat.mockImplementationOnce(() => new Promise(() => {}))
    const release = vi.fn()
    const adapter = createPooledNasSourceAdapter(transport, release)
    const controller = new AbortController()
    const pending = adapter.stat('a.mp4', controller.signal)
    controller.abort()
    await expect(pending).rejects.toBeDefined()
    expect(transport.close).toHaveBeenCalled()
    adapter.close()
    expect(release).toHaveBeenCalledWith(transport, false)
  })

  it('destroys read streams still open when it is closed', async () => {
    const transport = fakeTransport()
    const stream = new PassThrough()
    transport.read.mockResolvedValueOnce(stream)
    const adapter = createPooledNasSourceAdapter(transport, vi.fn())
    const result = await adapter.read('a.mp4', 'bytes=0-4')
    expect(result.status).toBe(206)
    adapter.close()
    expect(stream.destroyed).toBe(true)
  })
})
