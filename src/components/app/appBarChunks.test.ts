import {describe, expect, it, vi} from 'vitest'
import {prefetchChunks} from './appBarChunks'

describe('prefetchChunks', () => {
  it('starts every loader at once', () => {
    const loaders = [vi.fn(() => new Promise(() => {})), vi.fn(() => Promise.resolve())]
    prefetchChunks(loaders)
    expect(loaders[0]).toHaveBeenCalledTimes(1)
    expect(loaders[1]).toHaveBeenCalledTimes(1)
  })

  it('swallows failed and throwing loaders so startup is not interrupted', async () => {
    const rejected = vi.fn(() => Promise.reject(new Error('offline')))
    const throwing = vi.fn((): Promise<unknown> => { throw new Error('boom') })
    const after = vi.fn(() => Promise.resolve())
    expect(() => prefetchChunks([rejected, throwing, after])).not.toThrow()
    expect(after).toHaveBeenCalledTimes(1)
    await Promise.resolve()
  })
})
