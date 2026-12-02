import {afterEach, describe, expect, it} from 'vitest'
import {
  acquireHeavyLease,
  findHeavyLeaseConflict,
  listOtherClientsHeavyKinds,
  releaseHeavyLease,
  renewHeavyLease,
  resetHeavyLeasesForTests,
  setHeavyLeasesClockForTests,
} from './heavyTaskLeases'

afterEach(() => resetHeavyLeasesForTests())

describe('heavyTaskLeases', () => {
  it('blocks a conflicting task of another client', () => {
    expect(acquireHeavyLease({kind: 'mediaAdding', clientId: 'tab-a'}).ok).toBe(true)
    expect(acquireHeavyLease({kind: 'videoImages', clientId: 'tab-b'})).toEqual({ok: false, blockedBy: 'mediaAdding'})
    expect(acquireHeavyLease({kind: 'scraperBatch', clientId: 'tab-b'}).ok).toBe(true)
  })

  it('never blocks a client on its own leases', () => {
    acquireHeavyLease({kind: 'libraryHealthFix', clientId: 'tab-a', ttlMs: 60_000})
    expect(acquireHeavyLease({kind: 'videoImages', clientId: 'tab-a'}).ok).toBe(true)
    expect(findHeavyLeaseConflict('videoImages', 'tab-b')).toBe('libraryHealthFix')
  })

  it('treats anonymous callers as strangers to everyone, themselves included', () => {
    expect(acquireHeavyLease({kind: 'faceDetection', clientId: null}).ok).toBe(true)
    expect(acquireHeavyLease({kind: 'faceDetection', clientId: null})).toEqual({ok: false, blockedBy: 'faceDetection'})
    expect(acquireHeavyLease({kind: 'faceDetection', clientId: 'tab-a'}).ok).toBe(false)
  })

  it('lets an exclusive task block everything', () => {
    acquireHeavyLease({kind: 'libraryReset', clientId: 'tab-a'})
    expect(findHeavyLeaseConflict('markClipsExport', 'tab-b')).toBe('libraryReset')
  })

  it('expires client leases after their TTL unless renewed', () => {
    let now = 1_000
    setHeavyLeasesClockForTests(() => now)
    const lease = acquireHeavyLease({kind: 'moving', clientId: 'tab-a', ttlMs: 100})
    if (!lease.ok) throw new Error('expected lease')
    now = 1_090
    expect(renewHeavyLease(lease.token, 'tab-a', 100)).toBe(true)
    now = 1_150
    expect(findHeavyLeaseConflict('findMissing', 'tab-b')).toBe('moving')
    now = 1_200
    expect(findHeavyLeaseConflict('findMissing', 'tab-b')).toBeNull()
    expect(renewHeavyLease(lease.token, 'tab-a', 100)).toBe(false)
  })

  it('does not let another client renew or release a lease', () => {
    const lease = acquireHeavyLease({kind: 'moving', clientId: 'tab-a', ttlMs: 60_000})
    if (!lease.ok) throw new Error('expected lease')
    expect(renewHeavyLease(lease.token, 'tab-b')).toBe(false)
    releaseHeavyLease(lease.token, 'tab-b')
    expect(findHeavyLeaseConflict('moving', 'tab-b')).toBe('moving')
    releaseHeavyLease(lease.token, 'tab-a')
    expect(findHeavyLeaseConflict('moving', 'tab-b')).toBeNull()
  })

  it('does not renew a request-held lease', () => {
    const lease = acquireHeavyLease({kind: 'videoImages', clientId: 'tab-a'})
    if (!lease.ok) throw new Error('expected lease')
    expect(renewHeavyLease(lease.token, 'tab-a')).toBe(false)
  })

  it('lists the kinds other clients run', () => {
    acquireHeavyLease({kind: 'videoImages', clientId: 'tab-a'})
    acquireHeavyLease({kind: 'scraperBatch', clientId: 'tab-b'})
    expect(listOtherClientsHeavyKinds('tab-a')).toEqual(['scraperBatch'])
    expect(listOtherClientsHeavyKinds(null).sort()).toEqual(['scraperBatch', 'videoImages'])
  })
})
