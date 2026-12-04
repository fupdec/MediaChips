import {beforeEach, describe, expect, it, vi} from 'vitest'

vi.mock('@/services/notificationService', () => ({setNotification: vi.fn()}))
vi.mock('@/i18n/loadLocale', () => ({
  i18n: {global: {t: (key: string) => key}},
}))

import {setNotification} from '@/services/notificationService'
import {createBlockedNotifier} from './startDemoMode'

describe('demo restriction notice', () => {
  beforeEach(() => vi.clearAllMocks())

  it('explains limits only once even when blocked actions repeat much later', () => {
    vi.useFakeTimers()
    try {
      const notify = createBlockedNotifier()
      notify()
      notify()
      vi.advanceTimersByTime(60_000)
      notify()
      expect(setNotification).toHaveBeenCalledTimes(1)
      expect(setNotification).toHaveBeenCalledWith({
        type: 'info',
        title: 'demo.read_only_title',
        text: 'demo.read_only_text',
        timeout: 12_000,
      })
    } finally {
      vi.useRealTimers()
    }
  })

  it('allows a fresh demo load to explain its limits again', () => {
    createBlockedNotifier()()
    createBlockedNotifier()()
    expect(setNotification).toHaveBeenCalledTimes(2)
  })
})
