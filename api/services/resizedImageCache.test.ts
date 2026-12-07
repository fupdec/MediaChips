import {describe, expect, it, vi} from 'vitest'
import {createResizedImageCache, type ResizedImage} from './resizedImageCache'

const image = (bytes: number): ResizedImage => ({buffer: Buffer.alloc(bytes), width: 10, height: 10})
const stats = {size: 100, mtimeMs: 1000.7}

describe('createResizedImageCache', () => {
  it('remembers that the original needs no resize', async () => {
    const resize = vi.fn(async () => null)
    const cache = createResizedImageCache({resize})
    expect(await cache.get('/t/1.jpg', stats, 480)).toBeNull()
    expect(await cache.get('/t/1.jpg', stats, 480)).toBeNull()
    expect(resize).toHaveBeenCalledTimes(1)
  })

  it('reuses resized bytes and keys them by file version and maxEdge', async () => {
    const resize = vi.fn(async () => image(10))
    const cache = createResizedImageCache({resize})
    const first = await cache.get('/t/1.jpg', stats, 480)
    expect(await cache.get('/t/1.jpg', stats, 480)).toBe(first)
    await cache.get('/t/1.jpg', {...stats, mtimeMs: 2000}, 480)
    await cache.get('/t/1.jpg', {...stats, size: 101}, 480)
    await cache.get('/t/1.jpg', stats, 144)
    expect(resize).toHaveBeenCalledTimes(4)
  })

  it('shares one resize between concurrent requests', async () => {
    let release!: (value: ResizedImage) => void
    const resize = vi.fn(() => new Promise<ResizedImage>((resolve) => { release = resolve }))
    const cache = createResizedImageCache({resize})
    const a = cache.get('/t/1.jpg', stats, 480)
    const b = cache.get('/t/1.jpg', stats, 480)
    release(image(5))
    expect(await a).toBe(await b)
    expect(resize).toHaveBeenCalledTimes(1)
  })

  it('does not remember failures', async () => {
    const resize = vi.fn()
      .mockRejectedValueOnce(new Error('decode failed'))
      .mockResolvedValueOnce(null)
    const cache = createResizedImageCache({resize})
    await expect(cache.get('/t/1.jpg', stats, 480)).rejects.toThrow('decode failed')
    expect(await cache.get('/t/1.jpg', stats, 480)).toBeNull()
    expect(resize).toHaveBeenCalledTimes(2)
  })

  it('evicts least recently used entries within the byte and entry budgets', async () => {
    const resize = vi.fn(async () => image(40))
    const cache = createResizedImageCache({resize, maxBytes: 100, maxEntries: 10})
    await cache.get('/a', stats, 480)
    await cache.get('/b', stats, 480)
    await cache.get('/a', stats, 480) // touch a
    await cache.get('/c', stats, 480) // 120 bytes -> evicts b
    expect(cache.stats()).toEqual({entries: 2, bytes: 80})
    await cache.get('/a', stats, 480)
    expect(resize).toHaveBeenCalledTimes(3)
    await cache.get('/b', stats, 480)
    expect(resize).toHaveBeenCalledTimes(4)

    const few = createResizedImageCache({resize: async () => null, maxEntries: 2})
    await few.get('/a', stats, 480)
    await few.get('/b', stats, 480)
    await few.get('/c', stats, 480)
    expect(few.stats().entries).toBe(2)
  })

  it('serves but does not keep oversized results', async () => {
    const resize = vi.fn(async () => image(600))
    const cache = createResizedImageCache({resize, maxItemBytes: 500})
    await cache.get('/big', stats, 2048)
    await cache.get('/big', stats, 2048)
    expect(resize).toHaveBeenCalledTimes(2)
    expect(cache.stats()).toEqual({entries: 0, bytes: 0})
  })
})
