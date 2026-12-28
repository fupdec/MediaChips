import type {ApiRequest, ApiResponse} from '../../types/http'
import type {TaskControllerShared} from '../../types/tasks'
import {sendControllerError, sendOk} from '../../types/errors'
import {invalidateMediaDerivedCaches} from '../../services/mediaCacheInvalidation'
import {applyLibraryAction, previewLibraryAction} from '../../services/libraryActions'

export default function createTasksLibraryActionsController({db}: TaskControllerShared) {
  return {
    previewLibraryAction: async (req: ApiRequest, res: ApiResponse) => {
      try {
        sendOk(res, await previewLibraryAction(db, req.body.scope, req.body.steps))
      } catch (err) {
        sendControllerError(res, err, 'Some error occurred while preparing the action.')
      }
    },
    applyLibraryAction: async (req: ApiRequest, res: ApiResponse) => {
      try {
        const result = await applyLibraryAction(db, String(req.body.id))
        if (result.kind === 'applied') invalidateMediaDerivedCaches()
        sendOk(res, result)
      } catch (err) {
        sendControllerError(res, err, 'Some error occurred while applying the action.')
      }
    },
  }
}
