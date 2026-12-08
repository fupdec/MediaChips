import {expect, it} from 'vitest'
import {isLicenseExpiryValid} from './licenseExpiry'

it('accepts lifetime and current licenses but rejects expired or missing dates', () => {
  const now = Date.UTC(2026, 11, 8)
  for (const expiry of ['0000-00-00', '2026-12-08', '2099-01-01']) {
    expect(isLicenseExpiryValid(expiry, now)).toBe(true)
  }
  for (const expiry of ['2026-12-07', '', undefined, null, 0, 'garbage']) {
    expect(isLicenseExpiryValid(expiry, now)).toBe(false)
  }
})
