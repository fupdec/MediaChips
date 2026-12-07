import {describe, it, expect, vi} from 'vitest'
import {effectScope, nextTick, reactive, ref} from 'vue'
import {macVibrancyWanted, useMacWindowChrome} from '@/composable/useMacWindowChrome'

const macChrome = {sidebarChrome: true, isMac: true, macDesktopShell: true, winElectronUi: false, playerActive: false}

describe('macVibrancyWanted', () => {
  it('uses the sidebar material for the sidebar chrome in the macOS app', () => {
    expect(macVibrancyWanted(macChrome)).toBe(true)
  })

  it('drops it while the player shows native video under the page', () => {
    expect(macVibrancyWanted({...macChrome, playerActive: true})).toBe(false)
  })

  it('keeps the classic app bar opaque', () => {
    expect(macVibrancyWanted({...macChrome, sidebarChrome: false})).toBe(false)
  })

  it('never applies outside the macOS app or with forced Windows chrome', () => {
    expect(macVibrancyWanted({...macChrome, macDesktopShell: false})).toBe(false)
    expect(macVibrancyWanted({...macChrome, isMac: false})).toBe(false)
    expect(macVibrancyWanted({...macChrome, winElectronUi: true})).toBe(false)
  })
})

const mocks = vi.hoisted(() => ({invoke: vi.fn().mockResolvedValue(undefined)}))
const settings = reactive({system_dark_mode: '0'})
const current = ref({dark: true})
vi.mock('vuetify', () => ({useTheme: () => ({global: {current}})}))
vi.mock('@/stores/settings', () => ({useSettingsStore: () => settings}))
vi.mock('@/composable/useAppPlatform', () => ({detectAppPlatform: () => ({isMac: true})}))
vi.mock('@/services/tauriShell', () => ({
  isMacTauriShell: () => true,
  invokeDesktopShell: mocks.invoke,
}))
vi.mock('@/utils/electronUi', () => ({isMacDesktopShell: () => true, isWinElectronUi: () => false}))
vi.mock('@/utils/playerShellState', () => ({isPlayerUiActive: {value: false}}))
vi.mock('@/composable/macTrafficLightSync', () => ({scheduleMacTrafficLightSync: vi.fn()}))

describe('native appearance synchronization', () => {
  it('releases the native override when system sync is enabled even if the UI theme stays the same', async () => {
    mocks.invoke.mockClear()
    settings.system_dark_mode = '0'
    current.value = {dark: true}
    const scope = effectScope()
    try {
      scope.run(() => useMacWindowChrome(ref(true)))
      expect(mocks.invoke).toHaveBeenLastCalledWith('setMainWindowVibrancy', {enabled: true, dark: true})

      settings.system_dark_mode = '1'
      await nextTick()
      expect(mocks.invoke).toHaveBeenLastCalledWith('setMainWindowVibrancy', {enabled: true})

      // The OS listener changes the UI theme without pinning native appearance again.
      current.value = {dark: false}
      await nextTick()
      expect(mocks.invoke).toHaveBeenLastCalledWith('setMainWindowVibrancy', {enabled: true})

      settings.system_dark_mode = '0'
      await nextTick()
      expect(mocks.invoke).toHaveBeenLastCalledWith('setMainWindowVibrancy', {enabled: true, dark: false})
    } finally {
      scope.stop()
    }
  })
})
