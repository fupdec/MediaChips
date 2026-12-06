import {describe, expect, it, vi} from 'vitest'
import {createDirectorySizeCache} from './directorySizeCache'

const deferred = () => {
  let resolve!: (value: number) => void, reject!: (err: Error) => void
  const promise = new Promise<number>((res, rej) => { resolve = res; reject = rej })
  return {promise, resolve, reject}
}

describe('directory size cache', () => {
  it('shares one walk between identical requests and reuses it until it expires', async () => {
    let clock = 0
    const measure = vi.fn(async () => 42)
    const cache = createDirectorySizeCache({measure, ttlMs: 1000, now: () => clock})
    const [a, b] = await Promise.all([cache.get('/lib'), cache.get('/lib')])
    expect([a, b]).toEqual([42, 42])
    clock = 999
    await cache.get('/lib')
    expect(measure).toHaveBeenCalledTimes(1)
    clock = 1000
    await cache.get('/lib')
    expect(measure).toHaveBeenCalledTimes(2)
  })

  it('runs at most the configured number of walks at once', async () => {
    const pending = new Map<string, ReturnType<typeof deferred>>()
    const measure = vi.fn((directory: string) => { const d = deferred(); pending.set(directory, d); return d.promise })
    const cache = createDirectorySizeCache({measure, concurrency: 2})
    const results = ['/a', '/b', '/c'].map(directory => cache.get(directory))
    await Promise.resolve()
    expect(measure.mock.calls.map(call => call[0])).toEqual(['/a', '/b'])
    pending.get('/a')!.resolve(1)
    await results[0]
    await vi.waitFor(() => expect(measure).toHaveBeenCalledTimes(3))
    pending.get('/b')!.resolve(2); pending.get('/c')!.resolve(3)
    expect(await Promise.all(results)).toEqual([1, 2, 3])
  })

  it('does not keep failures and measures again after invalidation', async () => {
    const measure = vi.fn<(directory: string) => Promise<number>>()
      .mockRejectedValueOnce(new Error('du failed')).mockResolvedValue(7)
    const cache = createDirectorySizeCache({measure})
    await expect(cache.get('/lib')).rejects.toThrow('du failed')
    expect(await cache.get('/lib')).toBe(7)
    cache.invalidate('/lib')
    await cache.get('/lib')
    cache.invalidate()
    await cache.get('/lib')
    expect(measure).toHaveBeenCalledTimes(4)
  })
})
