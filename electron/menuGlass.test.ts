import {describe, expect, it, vi} from 'vitest'
import {menuGlassSupported, watchMenuGlass} from './menuGlass'

describe('menuGlassSupported', () => {
  it('trusts only GPU compositing', () => {
    expect(menuGlassSupported({gpu_compositing: 'enabled'})).toBe(true)
    for (const gpu_compositing of ['disabled_software', 'disabled_off', 'unavailable_software', undefined]) {
      expect(menuGlassSupported({gpu_compositing})).toBe(false)
    }
  })
})

describe('watchMenuGlass', () => {
  it('makes menus solid when the GPU is lost and restores the glass when it is back', () => {
    const appEvents: Record<string, (...args: any[]) => void> = {}
    const pageEvents: Record<string, () => void> = {}
    let gpu = 'enabled'
    const contents = {
      isDestroyed: () => false,
      isLoadingMainFrame: () => false,
      getType: () => 'window',
      executeJavaScript: vi.fn((_code: string) => Promise.resolve()),
      on: (name: string, handler: () => void) => { pageEvents[name] = handler },
    } as any
    watchMenuGlass({
      on: (name: string, handler: any) => { appEvents[name] = handler },
      getGPUFeatureStatus: () => ({gpu_compositing: gpu}),
    } as any, () => [contents])

    appEvents['web-contents-created']({}, contents)
    pageEvents['dom-ready']()
    expect(contents.executeJavaScript.mock.lastCall![0]).toContain('false')
    gpu = 'disabled_software'
    appEvents['gpu-info-update']()
    expect(contents.executeJavaScript.mock.lastCall![0]).toContain('true')
    gpu = 'enabled'
    appEvents['gpu-info-update']()
    expect(contents.executeJavaScript.mock.lastCall![0]).toContain('false')
  })
})
