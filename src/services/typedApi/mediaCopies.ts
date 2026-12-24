import {apiClient, buildApiUrl} from '../apiClient'
import {getAuthToken} from '../authSession'
import type {MediaCopies} from '@shared/mediaCopies'
const base = (id: number) => `/api/Media/${id}/copies`
export const mediaCopiesApi = {
  list: (id: number) => apiClient.get<MediaCopies>(base(id)),
  prefer: (id: number, copyId: string | null) => apiClient.put<MediaCopies>(`${base(id)}/preferred`, {copyId}),
  attachLocal: (id: number, path: string) => apiClient.post<MediaCopies>(`${base(id)}/local`, {path}, {timeout: 30 * 60_000}),
  detach: (id: number, copyId: string) => apiClient.delete<MediaCopies>(`${base(id)}/${encodeURIComponent(copyId)}`),
}
/** Saves one chosen copy to the user's device through the browser. Rejects when the source cannot be read. */
export async function downloadMediaCopy(id: number, copyId: string) {
  const query = `?copyId=${encodeURIComponent(copyId)}`
  const {data} = await apiClient.get<{name: string; size: number}>(`${base(id)}/download/info${query}`, {timeout: 60_000})
  const token = getAuthToken()
  const link = document.createElement('a')
  link.href = buildApiUrl(`${base(id)}/download${query}`) + (token ? `&token=${encodeURIComponent(token)}` : '')
  link.download = data.name
  link.click()
}
export function mediaCopyStreamUrl(id: number) {
  const token = getAuthToken()
  return buildApiUrl(`${base(id)}/stream`) + (token ? `?token=${encodeURIComponent(token)}` : '')
}
