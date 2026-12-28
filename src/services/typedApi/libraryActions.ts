import {API_ROUTES} from '@shared/api/routes'
import type {LibraryActionPreview, LibraryActionPreviewRequest, LibraryActionResult} from '@shared/libraryActions'
import {apiClient} from '../apiClient'

/** Imported directly by its dialog, so it does not weigh on the shared API bundle. */
export const libraryActionsApi = {
  preview: (body: LibraryActionPreviewRequest, signal?: AbortSignal) =>
    apiClient.post<LibraryActionPreview>(API_ROUTES.taskPreviewLibraryAction, body, {signal}).then((res) => res.data),
  apply: (id: string) =>
    apiClient.post<LibraryActionResult>(API_ROUTES.taskApplyLibraryAction, {id}).then((res) => res.data),
}
