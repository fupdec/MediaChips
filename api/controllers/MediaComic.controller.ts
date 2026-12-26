import {z} from 'zod'
import type {ApiDb} from '../types/db'
import type {ApiRequest, ApiResponse} from '../types/http'
import {HttpError, sendControllerError, sendOk} from '../types/errors'
import {comicHttpError, comics, type ComicService} from '../services/comics'
import {resizeImageToMaxEdge} from '../services/imageMedia'
import {COMIC_DIRECTIONS, COMIC_LAYOUTS} from '../../shared/comics'

export const ComicProgressSchema = z.object({
  page: z.number().int().min(0).optional(),
  finished: z.boolean().optional(),
}).refine((body) => body.page !== undefined || body.finished !== undefined)

export const ComicViewSchema = z.object({
  direction: z.enum(COMIC_DIRECTIONS).optional(),
  layout: z.enum(COMIC_LAYOUTS).optional(),
}).refine((body) => body.direction || body.layout)

const PageQuerySchema = z.object({maxEdge: z.coerce.number().int().min(64).max(4096).optional()})

export function createMediaComicController(db: ApiDb, service: ComicService = comics) {
  const mediaId = (req: ApiRequest) => {
    const id = z.coerce.number().int().positive().safeParse(req.params.id)
    if (!id.success) throw new HttpError(400, 'Invalid media id')
    return id.data
  }

  return {
    async details(req: ApiRequest, res: ApiResponse) {
      try {
        sendOk(res, await service.details(db, mediaId(req)))
      } catch (error) {
        sendControllerError(res, comicHttpError(error), 'Unable to open the comic')
      }
    },

    async page(req: ApiRequest, res: ApiResponse) {
      try {
        const index = z.coerce.number().int().min(0).safeParse(req.params.index)
        const query = PageQuerySchema.safeParse(req.query)
        if (!index.success || !query.success) throw new HttpError(400, 'Invalid page')
        let {data, mime} = await service.page(db, mediaId(req), index.data)
        if (query.data.maxEdge) {
          // An undecodable page is still sent as it is: the browser may know better.
          const small = await resizeImageToMaxEdge(data, query.data.maxEdge).catch(() => null)
          if (small) {
            data = small.buffer
            mime = 'image/jpeg'
          }
        }
        res.setHeader('Content-Type', mime)
        res.setHeader('X-Content-Type-Options', 'nosniff')
        res.setHeader('Content-Security-Policy', "default-src 'none'; sandbox")
        // The URL carries the file version, see ComicDetails.version.
        res.setHeader('Cache-Control', 'private, max-age=86400')
        res.end(data)
      } catch (error) {
        sendControllerError(res, comicHttpError(error), 'Unable to read the page')
      }
    },

    progress(req: ApiRequest, res: ApiResponse) {
      try {
        sendOk(res, service.saveProgress(db, mediaId(req), req.body))
      } catch (error) {
        sendControllerError(res, comicHttpError(error), 'Unable to save the reading progress')
      }
    },

    view(req: ApiRequest, res: ApiResponse) {
      try {
        service.saveView(db, mediaId(req), req.body)
        sendOk(res)
      } catch (error) {
        sendControllerError(res, comicHttpError(error), 'Unable to save the view')
      }
    },
  }
}
