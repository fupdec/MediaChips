import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {resetMacTrafficLightSyncForTests, scheduleMacTrafficLightSync} from '@/composable/macTrafficLightSync'

const invoke = vi.fn(() => Promise.resolve())
let rafCb: FrameRequestCallback | null = null

vi.mock('@/services/tauriShell', () => ({
  isMacTauriShell: () => true,
  invokeDesktopShell: (...args: unknown[]) => invoke(...args),
}))

describe('scheduleMacTrafficLightSync', () => {
  beforeEach(() => {
    resetMacTrafficLightSyncForTests()
    invoke.mockClear()
    rafCb = null
    vi.spyOn(window, 'requestAnimationFrame').mockImplementation((cb) => {
      rafCb = cb
      return 1
    })
  })

  afterEach(() => {
    vi.restoreAllMocks()
  })

  it('invokes sync once per scheduled frame', () => {
    scheduleMacTrafficLightSync()
    scheduleMacTrafficLightSync()
    expect(invoke).not.toHaveBeenCalled()
    rafCb?.(0)
    expect(invoke).toHaveBeenCalledTimes(1)
    expect(invoke).toHaveBeenCalledWith('syncMacTrafficLights')
  })
})