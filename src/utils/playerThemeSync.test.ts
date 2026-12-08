import {afterEach, describe, expect, it, vi} from 'vitest'
import {defaultSettingsState} from '@/types/settings'
import {publishPlayerTheme, subscribePlayerTheme} from './playerThemeSync'

class FakeChannel {
  static channels: FakeChannel[] = []
  onmessage: ((event: MessageEvent) => void) | null = null
  closed = false
  constructor(public name: string) {
    FakeChannel.channels.push(this)
  }
  postMessage(data: unknown) {
    for (const channel of FakeChannel.channels) {
      if (channel !== this && !channel.closed && channel.name === this.name) {
        channel.onmessage?.({data} as MessageEvent)
      }
    }
  }
  close() { this.closed = true }
}

afterEach(() => {
  vi.unstubAllGlobals()
  FakeChannel.channels = []
})

describe('player theme synchronization', () => {
  it('relays repeated theme and palette switches without unrelated settings and stops on cleanup', () => {
    vi.stubGlobal('BroadcastChannel', FakeChannel)
    const receive = vi.fn()
    const stop = subscribePlayerTheme(receive)
    const settings = defaultSettingsState()
    settings.darkMode = '1'
    publishPlayerTheme(settings)
    expect(receive).toHaveBeenLastCalledWith(expect.objectContaining({darkMode: '1'}))
    expect(receive.mock.calls[0][0]).not.toHaveProperty('passwordProtection')
    settings.darkMode = '0'
    settings.appColorLightPrimary = '#123456'
    publishPlayerTheme(settings)
    expect(receive).toHaveBeenLastCalledWith(expect.objectContaining({
      darkMode: '0', appColorLightPrimary: '#123456',
    }))
    stop()
    publishPlayerTheme(settings)
    expect(receive).toHaveBeenCalledTimes(2)
  })

  it('ignores malformed messages', () => {
    vi.stubGlobal('BroadcastChannel', FakeChannel)
    const receive = vi.fn()
    subscribePlayerTheme(receive)
    const sender = new FakeChannel('mediachips-player-theme')
    for (const data of [null, 'dark', {darkMode: '1'}]) sender.postMessage(data)
    expect(receive).not.toHaveBeenCalled()
  })

  it('works without BroadcastChannel support', () => {
    vi.stubGlobal('BroadcastChannel', undefined)
    expect(() => publishPlayerTheme(defaultSettingsState())).not.toThrow()
    expect(() => subscribePlayerTheme(vi.fn())()).not.toThrow()
  })
})
