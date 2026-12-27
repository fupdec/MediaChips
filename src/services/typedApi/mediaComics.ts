import type {AxiosRequestConfig} from 'axios'
import {apiClient, buildApiUrl} from '../apiClient'
import {getMediaToken} from '../authSession'
import type {ComicDetails, ComicDirection, ComicLayout, ComicProgress} from '@shared/comics'

const base = (id: number) => `/api/Media/${id}/comic`

export const mediaComicsApi = {
  /** Also reads the file into the library when that has not happened yet, or when the cover is gone. */
  details: (id: number, config?: AxiosRequestConfig) => apiClient.get<ComicDetails>(base(id), config),
  saveProgress: (id: number, body: {page?: number; finished?: boolean}) =>
    apiClient.put<ComicProgress>(`${base(id)}/progress`, body),
  saveView: (id: number, body: {direction?: ComicDirection; layout?: ComicLayout}) =>
    apiClient.put(`${base(id)}/view`, body),
}

export function comicPageUrl(comic: Pick<ComicDetails, 'mediaId' | 'version'>, page: number, maxEdge?: number): string {
  const params = new URLSearchParams({v: comic.version})
  if (maxEdge) params.set('maxEdge', String(maxEdge))
  const token = getMediaToken()
  if (token) params.set('token', token)
  return buildApiUrl(`${base(comic.mediaId)}/pages/${page}?${params}`)
}
