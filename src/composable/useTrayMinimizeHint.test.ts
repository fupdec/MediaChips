import {beforeEach, describe, expect, it, vi} from 'vitest'

const setNotification = vi.fn()
const markFeatureHintSeen = vi.fn(async () => {})
const isFeatureHintSeen = vi.fn(() => false)

vi.mock('@/stores/notifications', () => ({
  useNotificationsStore: () => ({setNotification}),
}))

vi.mock('@/services/featureHintPreferences', () => ({
  isFeatureHintSeen: (...args: unknown[]) => isFeatureHintSeen(...args),
  markFeatureHintSeen: (...args: unknown[]) => markFeatureHintSeen(...args),
}))

vi.mock('@/i18n/loadLocale', () => ({
  i18n: {
    global: {
      t: (key: string) => key,
    },
  },
}))

describe('maybeShowTrayMinimizeHint', () => {
  beforeEach(() => {
    vi.resetModules()
    setNotification.mockClear()
    markFeatureHintSeen.mockClear()
    isFeatureHintSeen.mockReset()
    isFeatureHintSeen.mockReturnValue(false)
  })

  it('shows a one-shot toast and marks the hint seen', async () => {
    const {maybeShowTrayMinimizeHint, TRAY_MINIMIZE_HINT_ID} = await import('./useTrayMinimizeHint')
    await maybeShowTrayMinimizeHint()
    expect(markFeatureHintSeen).toHaveBeenCalledWith(TRAY_MINIMIZE_HINT_ID)
    expect(setNotification).toHaveBeenCalledWith(expect.objectContaining({
      type: 'info',
      title: 'tray.minimized_title',
      text: 'tray.minimized_text',
      desktop: true,
    }))
  })

  it('skips when the hint was already seen', async () => {
    isFeatureHintSeen.mockReturnValue(true)
    const {maybeShowTrayMinimizeHint} = await import('./useTrayMinimizeHint')
    await maybeShowTrayMinimizeHint()
    expect(markFeatureHintSeen).not.toHaveBeenCalled()
    expect(setNotification).not.toHaveBeenCalled()
  })
})
