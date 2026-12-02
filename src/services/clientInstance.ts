import {HEAVY_TASK_CLIENT_HEADER} from '@shared/heavyTaskConflict'

function randomId(): string {
  const cryptoApi = globalThis.crypto
  if (cryptoApi && typeof cryptoApi.randomUUID === 'function') return cryptoApi.randomUUID()
  return `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`
}

/**
 * Identifies this page load (window or tab) to the server, so heavy-task locks of this tab
 * never block its own nested requests while other tabs and devices are kept out.
 * Not a secret and not stored: a reload is a new client whose old leases simply expire.
 */
export const CLIENT_INSTANCE_ID = randomId()

export function clientInstanceHeaders(): Record<string, string> {
  return {[HEAVY_TASK_CLIENT_HEADER]: CLIENT_INSTANCE_ID}
}
