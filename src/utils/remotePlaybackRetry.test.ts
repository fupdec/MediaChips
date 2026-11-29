import {describe, expect, it} from 'vitest'
import {MAX_REMOTE_NETWORK_RETRIES, remoteNetworkRetryDelayMs, shouldRetryRemoteNetworkError} from './remotePlaybackRetry'

describe('remote playback retry', () => {
  it('retries only remote network errors within the attempt limit', () => {
    expect(shouldRetryRemoteNetworkError({remote: true, mediaErrorCode: 2, attempts: 0})).toBe(true)
    expect(shouldRetryRemoteNetworkError({remote: true, mediaErrorCode: 2, attempts: MAX_REMOTE_NETWORK_RETRIES})).toBe(false)
    expect(shouldRetryRemoteNetworkError({remote: true, mediaErrorCode: 4, attempts: 0})).toBe(false)
    expect(shouldRetryRemoteNetworkError({remote: false, mediaErrorCode: 2, attempts: 0})).toBe(false)
  })
  it('backs off between attempts', () => {
    expect(remoteNetworkRetryDelayMs(1)).toBeLessThan(remoteNetworkRetryDelayMs(2))
  })
})
