import { describe, it, expect, vi, beforeEach } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'

const { persistOnboardingConfig } = vi.hoisted(() => ({
  persistOnboardingConfig: vi.fn(),
}))

vi.mock('@/composable/useWhatsNew', () => ({
  openWhatsNewIfNeeded: vi.fn(async () => undefined),
}))

vi.mock('@/services/onboardingConfig', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@/services/onboardingConfig')>()
  return {
    ...actual,
    persistOnboardingConfig: persistOnboardingConfig.mockImplementation(async (partial) => {
      const { useSettingsStore } = await import('@/stores/settings')
      useSettingsStore().$patch(partial)
    }),
  }
})

import { useAppStore } from '@/stores/app'
import { useDialogsStore } from '@/stores/dialogs'
import { useNotificationsStore } from '@/stores/notifications'
import { useSettingsStore } from '@/stores/settings'
import {
  shouldShowOnboarding,
  shouldAutoOpenOnboarding,
  openOnboardingIfNeeded,
  completeOnboarding,
  skipOnboarding,
  dismissOnboarding,
  syncOnboardingNotification,
} from '@/composable/useOnboarding'

describe('useOnboarding', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    vi.clearAllMocks()
  })

  it('shows onboarding when not completed and app is unlocked', () => {
    const settings = useSettingsStore()
    settings.onboardingCompleted = '0'

    expect(shouldShowOnboarding(false)).toBe(true)
  })

  it('hides onboarding for player windows and completed setups', () => {
    const settings = useSettingsStore()
    settings.onboardingCompleted = '1'

    expect(shouldShowOnboarding(true)).toBe(false)
    expect(shouldShowOnboarding(false)).toBe(false)
  })

  it('hides onboarding while the app is locked', () => {
    const settings = useSettingsStore()
    const app = useAppStore()
    settings.onboardingCompleted = '0'
    app.isLocked = true

    expect(shouldShowOnboarding(false)).toBe(false)
  })

  it('does not auto-open onboarding (Home banners replace the popup)', () => {
    const settings = useSettingsStore()
    settings.onboardingCompleted = '0'
    settings.onboardingPaused = '0'

    expect(shouldAutoOpenOnboarding(false)).toBe(false)
  })

  it('does not open the onboarding dialog automatically', () => {
    const settings = useSettingsStore()
    const dialogs = useDialogsStore()
    settings.onboardingCompleted = '0'
    settings.onboardingPaused = '0'

    openOnboardingIfNeeded(false)

    expect(dialogs.onboarding.show).toBe(false)
  })

  it('shows a resume notification when onboarding is paused', () => {
    const settings = useSettingsStore()
    const dialogs = useDialogsStore()
    const notifications = useNotificationsStore()
    settings.onboardingCompleted = '0'
    settings.onboardingPaused = '1'
    settings.onboardingStep = '2'

    openOnboardingIfNeeded(false)

    expect(dialogs.onboarding.show).toBe(false)
    expect(notifications.notifications.some((item) => item.source === 'onboarding')).toBe(true)
  })

  it('persists completion to global config when skipped or finished', async () => {
    const settings = useSettingsStore()
    const dialogs = useDialogsStore()
    settings.onboardingCompleted = '0'
    dialogs.onboarding.show = true

    await skipOnboarding()

    expect(dialogs.onboarding.show).toBe(false)
    expect(persistOnboardingConfig).toHaveBeenCalledWith({
      onboardingCompleted: '1',
      onboardingPaused: '0',
    })

    dialogs.onboarding.show = true
    await completeOnboarding()

    expect(dialogs.onboarding.show).toBe(false)
    expect(persistOnboardingConfig).toHaveBeenCalledWith({
      onboardingCompleted: '1',
      onboardingPaused: '0',
      onboardingStep: '0',
    })
  })

  it('pauses onboarding and creates a resume notification when dismissed', async () => {
    const settings = useSettingsStore()
    const dialogs = useDialogsStore()
    const notifications = useNotificationsStore()
    settings.onboardingCompleted = '0'
    dialogs.onboarding.show = true

    await dismissOnboarding(0)

    expect(dialogs.onboarding.show).toBe(false)
    expect(persistOnboardingConfig).toHaveBeenCalledWith({
      onboardingStep: '0',
      onboardingPaused: '1',
    })
    expect(notifications.notifications.some((item) => item.source === 'onboarding')).toBe(true)
  })

  it('removes the resume notification after completion', async () => {
    const settings = useSettingsStore()
    settings.onboardingCompleted = '0'
    settings.onboardingPaused = '1'
    settings.onboardingStep = '1'

    syncOnboardingNotification()
    expect(useNotificationsStore().notifications.some((item) => item.source === 'onboarding')).toBe(true)

    await completeOnboarding()

    expect(useNotificationsStore().notifications.some((item) => item.source === 'onboarding')).toBe(false)
  })
})
