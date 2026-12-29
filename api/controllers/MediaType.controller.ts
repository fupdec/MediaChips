import {getMediaTypeKey, isMediaKind} from '../../shared/mediaKinds'
import type { ApiDb } from '../types/db'
import { HttpError, sendControllerError, sendCreated, sendOk } from '../types/errors'
import type { ApiRequest, ApiResponse } from '../types/http'
import { getRequestBody } from '../types/http'
import type { MediaTypeWritePayload } from '@shared/api/payloads'
import { paramString } from '../types/errors'

import { createMediaTypesRepository, type MediaTypeInsert } from '../db/repositories/mediaTypes'

function normalizeMediaTypePayload(body: MediaTypeWritePayload): Partial<MediaTypeInsert> {
  const { hidden, name, extensions, icon, order, imageAspectRatio } = body
  return {
    name, extensions, icon, order, imageAspectRatio,
    ...(hidden !== undefined ? { hidden: Boolean(hidden) } : {}),
  }
}

export default function (db: ApiDb) {
  const mediaTypesRepo = createMediaTypesRepository(db.drizzle)

  const create = function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<MediaTypeWritePayload>(req)
      if (!body.name?.trim() || !body.extensions?.split(',').some(ext => ext.trim()) || !isMediaKind(body.type)) {
        throw new HttpError(400, 'Name, extensions and media kind are required')
      }
      // Match the sidebar, which appends new sections after the existing ones.
      const order = body.order ?? mediaTypesRepo.findAll().reduce((next, row) => Math.max(next, (row.order ?? 0) + 1), 1)
      const data = mediaTypesRepo.create({...normalizeMediaTypePayload(body), order, custom: true, type: body.type})
      sendCreated(res, data)
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while performing query.')
    }
  }

  const findAll = function (req: ApiRequest, res: ApiResponse) {
    try {
      const data = mediaTypesRepo.findAll()
      sendOk(res, data)
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while performing query.')
    }
  }

  const findOne = function (req: ApiRequest, res: ApiResponse) {
    try {
      const data = mediaTypesRepo.findById(Number(req.params.id)) ?? null
      sendOk(res, data && {...data, hasMedia: mediaTypesRepo.hasMedia(data.id)})
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while performing query.')
    }
  }

  const update = function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<MediaTypeWritePayload>(req)
      const id = Number(paramString(req.params.id))
      const row = mediaTypesRepo.findById(id)
      if (!row) throw new HttpError(404, 'Media type not found')
      const patch = normalizeMediaTypePayload(body)
      if (body.type !== undefined && body.type !== getMediaTypeKey(row)) {
        if (!row.custom) throw new HttpError(403, 'Built-in media kind cannot change')
        if (!isMediaKind(body.type)) throw new HttpError(400, 'Invalid media kind')
        if (mediaTypesRepo.hasMedia(id)) throw new HttpError(409, 'Media type still has media')
        patch.type = body.type
      }
      mediaTypesRepo.updateById(id, patch)
      sendOk(res)
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while performing query.')
    }
  }

  const deleteOne = function (req: ApiRequest, res: ApiResponse) {
    try {
      const result = mediaTypesRepo.deleteUnusedCustom(Number(req.params.id))
      if (result.reason === 'not_found') throw new HttpError(404, 'Media type not found')
      if (result.reason === 'built_in') throw new HttpError(403, 'Built-in media types cannot be deleted')
      if (result.reason === 'in_use') {
        throw new HttpError(409, 'Media type still has media', {code: 'media_type_in_use', mediaCount: result.mediaCount})
      }
      sendOk(res)
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while performing query.')
    }
  }

  return {
    create,
    findAll,
    findOne,
    update,
    deleteOne,
  }
}
