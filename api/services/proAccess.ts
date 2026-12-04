import {hasProAccess, type ProFeature} from '../../shared/proAccess'

export type ProAccessState = {
  registered: boolean
  settled: boolean
  grandfathered: boolean
  trialStartedAt?: string
  trialLastSeenAt?: string
}

let readState: () => ProAccessState = () => ({registered: false, settled: false, grandfathered: false})

/** The server owns this reader; request payloads never supply entitlement decisions. */
export function configureProAccess(reader: () => ProAccessState): void {
  readState = reader
}

export function canUseProFeature(_feature: ProFeature): boolean {
  const state = readState()
  // An uninitialised server must not grant paid operations.
  return state.registered || state.settled && hasProAccess(state)
}
