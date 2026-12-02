import {describe, expect, it, vi} from 'vitest'
import {clearStaleServiceWorkers, STALE_SERVICE_WORKER_STORAGES} from './serviceWorkerCleanup'

describe('clearStaleServiceWorkers', () => {
  it('clears service workers and their caches only', async () => {
    const clearStorageData = vi.fn(async () => {})
    await clearStaleServiceWorkers({clearStorageData} as never)
    expect(clearStorageData).toHaveBeenCalledWith({storages: ['serviceworkers', 'cachestorage']})
    expect(STALE_SERVICE_WORKER_STORAGES).not.toContain('localstorage')
    expect(STALE_SERVICE_WORKER_STORAGES).not.toContain('cookies')
  })

  it('never throws, so a failure cannot block startup', async () => {
    const logWarn = vi.fn()
    const clearStorageData = vi.fn(async () => { throw new Error('profile locked') })
    await expect(clearStaleServiceWorkers({clearStorageData} as never, logWarn)).resolves.toBeUndefined()
    expect(logWarn).toHaveBeenCalledWith(expect.stringContaining('profile locked'))
  })
})
