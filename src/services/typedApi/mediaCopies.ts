import {apiClient, buildApiUrl} from '../apiClient'
import {getMediaToken} from '../authSession'
import {isElectron} from '../electronBridge'
import {startDeviceDownload} from '../deviceDownloads'
import type {MediaCopies} from '@shared/mediaCopies'
const base = (id: number) => `/api/Media/${id}/copies`
export const mediaCopiesApi = {
  list: (id: number) => apiClient.get<MediaCopies>(base(id)),
  prefer: (id: number, copyId: string | null) => apiClient.put<MediaCopies>(`${base(id)}/preferred`, {copyId}),
  attachLocal: (id: number, path: string) => apiClient.post<MediaCopies>(`${base(id)}/local`, {path}, {timeout: 30 * 60_000}),
  detach: (id: number, copyId: string) => apiClient.delete<MediaCopies>(`${base(id)}/${encodeURIComponent(copyId)}`),
}
/**
 * Saves one chosen copy to the user's device. The desktop app downloads it itself and shows it among tasks;
 * a link would open the system browser there. Rejects when the source cannot be read.
 * False when the user closed the save dialog.
 */
export async function downloadMediaCopy(id: number, copyId: string): Promise<boolean> {
  const query = `?copyId=${encodeURIComponent(copyId)}`
  const {data} = await apiClient.get<{name: string; size: number}>(`${base(id)}/download/info${query}`, {timeout: 60_000})
  const token = getMediaToken()
  const url = buildApiUrl(`${base(id)}/download${query}`)
  if (isElectron()) {
    return startDeviceDownload({url: new URL(url, window.location.href).toString(), name: data.name, mediaId: id, copyId, ...(token ? {token} : {})})
  }
  const link = document.createElement('a')
  link.href = url + (token ? `&token=${encodeURIComponent(token)}` : '')
  link.download = data.name
  link.click()
  return true
}
export function mediaCopyStreamUrl(id: number) {
  const token = getMediaToken()
  return buildApiUrl(`${base(id)}/stream`) + (token ? `?token=${encodeURIComponent(token)}` : '')
}
