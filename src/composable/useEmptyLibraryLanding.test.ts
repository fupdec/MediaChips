import {beforeEach, describe, expect, it, vi} from 'vitest'
import {initialLibraryTotal, prepareEmptyLibrary} from './useEmptyLibraryLanding'

const {app, stats, seed} = vi.hoisted(() => ({
  app: {dbPath: 'first', mediaTypes: [{id: 1, type: 'video'}]},
  stats: vi.fn(),
  seed: vi.fn(),
}))

vi.mock('@/stores/app', () => ({useAppStore: () => app}))
vi.mock('@/services/typedApi', () => ({typedApi: {getHomeExtendedStats: stats}}))
vi.mock('@/services/ensureStarterMeta', () => ({ensureStarterMeta: seed}))
vi.mock('@/utils/mediaType', () => ({isManagedMediaType: () => true}))

describe('empty library startup', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    app.dbPath = 'first'
    stats.mockResolvedValue({data: {total: 0}})
  })

  it('shares the initial count with Home and seeds an empty library once', async () => {
    const ready = prepareEmptyLibrary()
    expect(await initialLibraryTotal()).toBe(0)
    await ready
    expect(stats).toHaveBeenCalledTimes(1)
    expect(seed).toHaveBeenCalledExactlyOnceWith({mediaTypeIds: [1]})
    stats.mockResolvedValue({data: {total: 3}})
    expect(await initialLibraryTotal()).toBe(3)
  })

  it('ignores an empty result from the previous database', async () => {
    const ready = prepareEmptyLibrary()
    app.dbPath = 'second'
    stats.mockResolvedValue({data: {total: 5}})
    await Promise.all([ready, prepareEmptyLibrary()])
    expect(stats).toHaveBeenCalledTimes(2)
    expect(seed).not.toHaveBeenCalled()
  })
})
