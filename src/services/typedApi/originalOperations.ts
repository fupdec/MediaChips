import {apiClient} from '../apiClient'
import type {OriginalCopy, OriginalJob, OriginalOperation, OriginalTarget} from '@shared/originalOperations'
const base = '/api/original-operations'
export type OriginalSourceInfo = {provider: 'local' | 'nas' | 'gdrive' | 'onedrive' | 'dropbox'; path: string; name: string; ext?: string | null; parentKey?: string; source: OriginalTarget; writable: boolean
  /** Set when this is another copy, not the card's own file. */
  copyId?: string}
export type OriginalSourceLookup = {mediaId: number; copies?: OriginalCopy[]; info?: OriginalSourceInfo; error?: string}
export type OriginalDestination = {id: string; provider: OriginalSourceInfo['provider']; name: string; writable: boolean}
export const originalOperationsApi = {
  destinations: () => apiClient.get<OriginalDestination[]>(`${base}/destinations`),
  source: (id: number) => apiClient.get<OriginalSourceInfo>(`${base}/media/${id}`),
  sources: (ids: number[], copies: Record<number, string> = {}) => apiClient.post<{items: OriginalSourceLookup[]}>(`${base}/media/sources`,
    {ids, ...(Object.keys(copies).length ? {copies} : {})}),
  jobs: () => apiClient.get<OriginalJob[]>(`${base}/jobs`),
  job: (id: string) => apiClient.get<OriginalJob>(`${base}/jobs/${id}`),
  create: (items: OriginalOperation[], options: {continueOnError?: boolean} = {}) => apiClient.post<OriginalJob>(`${base}/jobs`, {items, ...options}),
  retry: (id: string, conflict: OriginalOperation['conflict']) => apiClient.post<OriginalJob>(`${base}/jobs/${id}/retry`, {conflict}),
  cancel: (id: string) => apiClient.post(`${base}/jobs/${id}/cancel`),
  upload: (id: string, itemId: string, file: File) => apiClient.put<OriginalJob>(`${base}/jobs/${id}/uploads/${itemId}`, file, {headers: {'Content-Type': 'application/octet-stream'}}),
}
