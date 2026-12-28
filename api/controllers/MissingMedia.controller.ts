import type {ApiDb} from '../types/db'
import type {ApiRequest, ApiResponse} from '../types/http'
import {HttpError, sendControllerError, sendOk} from '../types/errors'
import {getMissingMediaCardStatus, restoreMissingMedia, trashMissingMedia} from '../services/missingMediaTrash'
import {missingMediaLibraryToken} from '../services/missingMediaVolumes'

export function createMissingMediaController(db: ApiDb) {
  return {
    async status(req: ApiRequest, res: ApiResponse) {
      try {
        const changed = () => new HttpError(409, 'The active library changed.', {code: 'library_changed'})
        const expected = req.body.library as string | undefined
        if (expected !== undefined && missingMediaLibraryToken(db) !== expected) throw changed()
        const status = await getMissingMediaCardStatus(db, req.body.id, req.body.path)
        if (expected !== undefined && status.library !== expected) throw changed()
        sendOk(res, status)
      } catch (error) {
        sendControllerError(res, error, 'Unable to check the missing file.')
      }
    },
    async trash(req: ApiRequest, res: ApiResponse) {
      try {
        sendOk(res, await trashMissingMedia(db, req.body))
      } catch (error) {
        sendControllerError(res, error, 'Unable to move missing cards to Trash.')
      }
    },
    restore(req: ApiRequest, res: ApiResponse) {
      try {
        sendOk(res, restoreMissingMedia(db, req.body))
      } catch (error) {
        sendControllerError(res, error, 'Unable to restore cards from Trash.')
      }
    },
  }
}
