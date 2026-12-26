import {apiClient, buildApiUrl} from '../apiClient'
import {getAuthToken} from '../authSession'
import {clientInstanceHeaders} from '../clientInstance'
import type {HeavyTaskKind, HeavyTaskLeaseResponse} from '@shared/heavyTaskConflict'

const BASE = '/api/background-tasks/heavy-leases'

/** Server leases that keep other tabs and devices from starting conflicting heavy tasks. */
export const heavyTasksApi = {
  acquire: (kind: HeavyTaskKind) => apiClient.post<HeavyTaskLeaseResponse>(BASE, {kind}, {timeout: 10_000}),
  renew: (token: string) => apiClient.post<void>(`${BASE}/${encodeURIComponent(token)}/renew`, undefined, {timeout: 10_000}),
  release: (token: string) => apiClient.delete<void>(`${BASE}/${encodeURIComponent(token)}`, {timeout: 10_000}),
  /** For a page that is going away: axios requests are cancelled with it, a keepalive fetch is not. */
  releaseOnUnload: (token: string) => {
    const authToken = getAuthToken()
    void fetch(buildApiUrl(`${BASE}/${encodeURIComponent(token)}`), {
      method: 'DELETE',
      keepalive: true,
      headers: {...clientInstanceHeaders(), ...(authToken ? {Authorization: `Bearer ${authToken}`} : {})},
    }).catch(() => {})
  },
}
