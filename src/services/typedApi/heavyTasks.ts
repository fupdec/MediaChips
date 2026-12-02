import {apiClient} from '../apiClient'
import type {HeavyTaskKind, HeavyTaskLeaseResponse} from '@shared/heavyTaskConflict'

const BASE = '/api/background-tasks/heavy-leases'

/** Server leases that keep other tabs and devices from starting conflicting heavy tasks. */
export const heavyTasksApi = {
  acquire: (kind: HeavyTaskKind) => apiClient.post<HeavyTaskLeaseResponse>(BASE, {kind}, {timeout: 10_000}),
  renew: (token: string) => apiClient.post<void>(`${BASE}/${encodeURIComponent(token)}/renew`, undefined, {timeout: 10_000}),
  release: (token: string) => apiClient.delete<void>(`${BASE}/${encodeURIComponent(token)}`, {timeout: 10_000}),
}
