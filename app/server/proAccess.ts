import {decideProAccessMigration} from '../../shared/proAccess'
import {machineIdSync} from 'node-machine-id'
import type {ServerConfig} from '../types/server'
import {configureProAccess} from '../../api/services/proAccess'
import {isMsStoreBuild} from '../../shared/buildFlags'
import {proEntitlementPath, syncProEntitlement} from './proEntitlement'

export function isRegisteredLicense(registration: unknown, fingerprint: string, now = Date.now()): boolean {
  try {
    const info = JSON.parse(typeof registration === 'string' ? registration : '')
    return !!fingerprint && typeof info?.license_expiry === 'string'
      && info.license_expiry >= new Date(now).toISOString().slice(0, 10)
      && [info.fingerprint_1, info.fingerprint_2, info.fingerprint_3].includes(fingerprint)
  } catch { return false }
}

export function initializeProAccess(
  config: ServerConfig,
  configPath: string,
  libraryCount: number | (() => number),
): void {
  const readLibraryCount = typeof libraryCount === 'function' ? libraryCount : () => libraryCount
  // Settled installs never need the media COUNT; only the first Pro migration does.
  const decision = decideProAccessMigration({
    settled: config.proAccessSettled === '1',
    capWasSettled: config.freeLibraryCapSettled === '1',
    libraryCount: config.proAccessSettled === '1' ? 0 : readLibraryCount(),
  })
  if (decision.run) {
    config.proAccessSettled = '1'
    config.proFeaturesGrandfathered = decision.grandfathered ? '1' : '0'
    config.proTrialStartedAt = decision.trialStartedAt
    syncProEntitlement(config as unknown as Record<string, unknown>, proEntitlementPath(configPath))
  }
  // Lazy OS fingerprint: license checks pay this once, cold ping does not.
  let fingerprint: string | undefined
  const readFingerprint = () => {
    if (fingerprint !== undefined) return fingerprint
    try {
      fingerprint = machineIdSync()
    } catch {
      fingerprint = ''
    }
    return fingerprint
  }
  configureProAccess(() => {
    syncProEntitlement(config as unknown as Record<string, unknown>, proEntitlementPath(configPath))
    return {
      registered: isMsStoreBuild() || isRegisteredLicense(config.registration, readFingerprint()),
      settled: config.proAccessSettled === '1',
      grandfathered: config.proFeaturesGrandfathered === '1',
      trialStartedAt: config.proTrialStartedAt,
      trialLastSeenAt: config.proTrialLastSeenAt,
    }
  })
}
