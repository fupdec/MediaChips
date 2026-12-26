// @vitest-environment node
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import fs from 'fs'
import parcel from '@parcel/watcher'
import {ParcelFolderWatcher, nextPollDelayMs} from './parcelFolderWatcher'

describe('settled folder change notifications', () => {
  let watcher: ParcelFolderWatcher
  beforeEach(() => {
    vi.useFakeTimers()
    vi.spyOn(fs, 'existsSync').mockReturnValue(true)
    watcher = new ParcelFolderWatcher({folderPaths: ['/library'], extensionsByFolder: {'/library': ['mp4']}, excludedPaths: ['/library/excluded']})
  })
  afterEach(async () => { await watcher.close(); vi.useRealTimers(); vi.restoreAllMocks() })
  const events = (input: Array<{type: 'create' | 'update' | 'delete'; path: string}>) => {
    // Feed the same native events as @parcel/watcher without requiring an OS subscription.
    const receiver = watcher as unknown as {handleNativeEvents(events: typeof input, root: string): void}
    receiver.handleNativeEvents(input, '/library')
  }
  it('settles repeated writes into one change notification', async () => {
    const changed = vi.fn(); watcher.on('change', changed)
    for (let n = 0; n < 10; n++) events([{type: 'update', path: '/library/movie.mp4'}])
    expect(changed).not.toHaveBeenCalled()
    await vi.runAllTimersAsync()
    expect(changed.mock.calls).toEqual([['/library/movie.mp4']])
  })
  it('preserves a pending create when later write events arrive', async () => {
    const added = vi.fn(), changed = vi.fn(); watcher.on('add', added).on('change', changed)
    events([{type: 'create', path: '/library/new.mp4'}, {type: 'update', path: '/library/new.mp4'}])
    await vi.runAllTimersAsync()
    expect(added.mock.calls).toEqual([['/library/new.mp4']]); expect(changed).not.toHaveBeenCalled()
  })
  it('honors exclusions and cancels a pending change on deletion or close', async () => {
    const changed = vi.fn(); watcher.on('change', changed)
    events([{type: 'update', path: '/library/excluded/movie.mp4'}, {type: 'update', path: '/library/movie.txt'},
      {type: 'update', path: '/library/deleted.mp4'}, {type: 'delete', path: '/library/deleted.mp4'}, {type: 'update', path: '/library/closing.mp4'}])
    await watcher.close(); await vi.runAllTimersAsync()
    expect(changed).not.toHaveBeenCalled()
  })
})

describe('polling of network folders', () => {
  beforeEach(() => { vi.useFakeTimers() })
  afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks() })

  it('never starts a pass while the previous one is still reading the folder', async () => {
    let running = 0, most = 0, passes = 0
    vi.spyOn(parcel, 'writeSnapshot').mockResolvedValue(undefined as never)
    vi.spyOn(fs.promises, 'rename').mockResolvedValue(undefined)
    vi.spyOn(parcel, 'getEventsSince').mockImplementation(async () => {
      running += 1; passes += 1; most = Math.max(most, running)
      await new Promise((resolve) => setTimeout(resolve, 5000))
      running -= 1
      return []
    })
    const watcher = new ParcelFolderWatcher({folderPaths: ['//nas/media'], extensionsByFolder: {'//nas/media': ['mp4']}})
    await (watcher as unknown as {startPolling(root: string): Promise<void>}).startPolling('//nas/media')
    await vi.advanceTimersByTimeAsync(60_000)
    expect(most).toBe(1)
    expect(passes).toBe(3)
    await watcher.close()
    await vi.advanceTimersByTimeAsync(60_000)
    expect(passes).toBe(3)
  })

  it('takes the new snapshot before reading the changes', async () => {
    const order: string[] = []
    vi.spyOn(parcel, 'writeSnapshot').mockImplementation((async () => { order.push('snapshot') }) as never)
    vi.spyOn(fs.promises, 'rename').mockImplementation(async () => { order.push('swap') })
    vi.spyOn(parcel, 'getEventsSince').mockImplementation(async () => { order.push('events'); return [] })
    const watcher = new ParcelFolderWatcher({folderPaths: ['//nas/media'], extensionsByFolder: {}})
    await (watcher as unknown as {startPolling(root: string): Promise<void>}).startPolling('//nas/media')
    await vi.advanceTimersByTimeAsync(1000)
    expect(order).toEqual(['snapshot', 'snapshot', 'events', 'swap'])
    await watcher.close()
  })

  it('rests longer after a slow pass, within limits', () => {
    expect(nextPollDelayMs(10)).toBe(1000)
    expect(nextPollDelayMs(5000)).toBe(20_000)
    expect(nextPollDelayMs(120_000)).toBe(60_000)
  })
})
