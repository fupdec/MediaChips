import {afterEach, describe, expect, it, vi} from 'vitest'
import {canUseProFeature, configureProAccess} from './proAccess'

afterEach(() => {
  vi.useRealTimers()
  configureProAccess(() => ({registered: false, settled: false, grandfathered: false}))
})

describe('server Pro access', () => {
  it('fails closed before initialization and allows licensed and grandfathered installs', () => {
    expect(canUseProFeature('faces')).toBe(false)
    configureProAccess(() => ({registered: true, settled: false, grandfathered: false}))
    expect(canUseProFeature('faces')).toBe(true)
    configureProAccess(() => ({registered: false, settled: true, grandfathered: true}))
    expect(canUseProFeature('faces')).toBe(true)
  })
  it('expires the trial without restarting and rejects clock rollback', () => {
    vi.useFakeTimers()
    const start = Date.UTC(2026, 10, 1)
    const state = {registered: false, settled: true, grandfathered: false, trialStartedAt: new Date(start).toISOString(), trialLastSeenAt: ''}
    configureProAccess(() => state)
    vi.setSystemTime(start + 29 * 86400000)
    expect(canUseProFeature('ai_search')).toBe(true)
    vi.setSystemTime(start + 30 * 86400000)
    expect(canUseProFeature('ai_search')).toBe(false)
    state.trialLastSeenAt = new Date().toISOString()
    vi.setSystemTime(start)
    expect(canUseProFeature('ai_search')).toBe(false)
  })
})
