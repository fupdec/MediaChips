import {afterEach, describe, expect, it, vi} from 'vitest'
import {
  getNowPlayingMediaId,
  installNowPlayingMediaListener,
  resetNowPlayingMediaForTests,
  resolveNowPlayingMediaId,
  setNowPlayingMediaId,
} from '@/utils/nowPlayingMedia'

class FakeBroadcastChannel {
  static instances: FakeBroadcastChannel[] = []
  name: string
  private listeners = new Set<(event: MessageEvent) => void>()

  constructor(name: string) {
    this.name = name
    FakeBroadcastChannel.instances.push(this)
  }

  postMessage(data: unknown) {
    for (const ch of FakeBroadcastChannel.instances) {
      if (ch === this || ch.name !== this.name) continue
      for (const listener of ch.listeners) {
        listener({data} as MessageEvent)
      }
    }
  }

  addEventListener(_type: string, listener: (event: MessageEvent) => void) {
    this.listeners.add(listener)
  }

  removeEventListener(_type: string, listener: (event: MessageEvent) => void) {
    this.listeners.delete(listener)
  }

  close() {
    this.listeners.clear()
    FakeBroadcastChannel.instances = FakeBroadcastChannel.instances.filter((ch) => ch !== this)
  }
}

describe('nowPlayingMedia', () => {
  afterEach(() => {
    resetNowPlayingMediaForTests()
    FakeBroadcastChannel.instances = []
    vi.unstubAllGlobals()
  })

  it('stores a positive media id and clears invalid values', () => {
    setNowPlayingMediaId(42, {broadcast: false})
    expect(getNowPlayingMediaId()).toBe(42)
    setNowPlayingMediaId(0, {broadcast: false})
    expect(getNowPlayingMediaId()).toBeNull()
    setNowPlayingMediaId(null, {broadcast: false})
    expect(getNowPlayingMediaId()).toBeNull()
  })

  it('mirrors the separate player id into the main window listener', () => {
    vi.stubGlobal('BroadcastChannel', FakeBroadcastChannel as unknown as typeof BroadcastChannel)
    const stop = installNowPlayingMediaListener()
    setNowPlayingMediaId(7)
    expect(getNowPlayingMediaId()).toBe(7)
    stop()
  })

  it('applies broadcasts from another channel instance', () => {
    vi.stubGlobal('BroadcastChannel', FakeBroadcastChannel as unknown as typeof BroadcastChannel)
    const stop = installNowPlayingMediaListener()
    const publisher = new FakeBroadcastChannel('mediachips-now-playing')
    publisher.postMessage({mediaId: 99})
    expect(getNowPlayingMediaId()).toBe(99)
    publisher.postMessage({mediaId: null})
    expect(getNowPlayingMediaId()).toBeNull()
    stop()
  })

  it('resolves the playlist cursor before the still-loading media object', () => {
    expect(resolveNowPlayingMediaId({
      active: true,
      nowPlaying: 1,
      playlist: [{id: 10}, {id: 20}],
      media: {id: 10},
    })).toBe(20)
    expect(resolveNowPlayingMediaId({
      active: true,
      nowPlaying: 0,
      playlist: [],
      media: {id: 7},
    })).toBe(7)
    expect(resolveNowPlayingMediaId({
      active: false,
      nowPlaying: 0,
      playlist: [{id: 3}],
      media: {id: 3},
    })).toBeNull()
  })
})
