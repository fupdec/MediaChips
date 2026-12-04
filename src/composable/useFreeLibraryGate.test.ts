import {afterEach, expect, it, vi} from 'vitest'
import {createPinia, setActivePinia} from 'pinia'
import {effectScope, nextTick} from 'vue'
import {useAppStore} from '@/stores/app'
import {useRegistrationStore} from '@/stores/registration'
import {useFreeLibraryGate} from './useFreeLibraryGate'

vi.mock('@/stores/dialogs', () => ({useDialogsStore: () => ({openPaywall: vi.fn()})}))
afterEach(() => vi.useRealTimers())

it('allows imports above 300 during trial and blocks new imports after expiry without removing media', async () => {
  vi.useFakeTimers()
  setActivePinia(createPinia())
  const start = Date.UTC(2026, 10, 1)
  vi.setSystemTime(start + 29 * 86400000)
  const app = useAppStore()
  app.config = {proAccessSettled: '1', proTrialStartedAt: new Date(start).toISOString(), freeLibraryGrandfathered: '0'} as never
  const registration = useRegistrationStore()
  registration.libraryCount = 1500
  vi.spyOn(registration, 'refreshLibraryCount').mockResolvedValue(1500)
  const scope = effectScope()
  const gate = scope.run(() => useFreeLibraryGate())!
  try {
    expect(gate.atCap.value).toBe(false)
    expect(await gate.ensureCanImportMedia()).toBe(true)
    vi.advanceTimersByTime(86400000)
    await nextTick()
    expect(gate.atCap.value).toBe(true)
    expect(await gate.ensureCanImportMedia()).toBe(false)
    expect(registration.libraryCount).toBe(1500)
  } finally { scope.stop() }
})
