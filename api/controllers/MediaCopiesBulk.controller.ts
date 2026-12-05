import {z} from 'zod'
import type {ApiDb} from '../types/db'
import type {ApiRequest, ApiResponse} from '../types/http'
import {sendControllerError, sendOk} from '../types/errors'
import {previewDetachCopies, applyDetachCopies} from '../services/mediaSources/copyBulkDetach'

export const DetachCopiesQuerySchema = z.object({prefix: z.string().trim().max(4096).optional(), onlyUnavailable: z.boolean().optional(),
  mediaIds: z.array(z.number().int().positive()).max(500_000).optional(), allExceptPrimary: z.boolean().optional()})
  .refine(query => query.allExceptPrimary ? Boolean(query.mediaIds) : Boolean(query.prefix), {message: 'prefix or allExceptPrimary with mediaIds is required'})
export const DetachCopiesApplySchema = DetachCopiesQuerySchema.and(z.object({expectedCopies: z.number().int().min(0)}))

export function createMediaCopiesBulkController(db: ApiDb) {
  return {
    preview(req: ApiRequest, res: ApiResponse) {
      try { sendOk(res, previewDetachCopies(db, req.body)) } catch (error) { sendControllerError(res, error, 'Unable to preview copy detachment') }
    },
    apply(req: ApiRequest, res: ApiResponse) {
      try { sendOk(res, applyDetachCopies(db, req.body)) } catch (error) { sendControllerError(res, error, 'Unable to detach copies') }
    },
  }
}
