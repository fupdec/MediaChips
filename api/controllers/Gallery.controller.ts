import type {ApiDb} from '../types/db'
import {HttpError, sendBadRequest, sendControllerError, sendCreated, sendNotFound, sendOk} from '../types/errors'
import type {ApiRequest, ApiResponse} from '../types/http'
import {getRequestBody} from '../types/http'
import {createGalleriesRepository} from '../db/repositories/galleries'
import type {GalleryKind, GallerySort} from '../../shared/galleries'
import {createTagsRepository} from '../db/repositories/tags'
import {applyGalleryTagsToImages, syncGalleries} from '../services/galleries'

interface UpdateBody {
  title?: string
  date?: string | null
  details?: string | null
  rating?: number
  favorite?: boolean
  coverMediaId?: number | null
}

export default function createGalleryController(db: ApiDb) {
  const repo = createGalleriesRepository(db.drizzle)

  const idOf = (value: unknown): number | null => {
    const id = Number(Array.isArray(value) ? value[0] : value)
    return Number.isInteger(id) && id > 0 ? id : null
  }
  const queryNumber = (value: unknown): number | undefined => {
    const n = Number(Array.isArray(value) ? value[0] : value)
    return Number.isFinite(n) ? n : undefined
  }

  /** Folder and zip galleries mirror the folder, so their image list is not edited by hand. */
  const sendConflict = (res: ApiResponse) =>
    sendControllerError(res, new HttpError(409, 'Images of a folder or zip gallery follow the folder.'), 'Conflict')

  const sync = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const detect = (req.body as {detect?: string} | undefined)?.detect === 'untagged' ? 'untagged' : 'new'
      sendOk(res, syncGalleries(db, {detect}))
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while scanning galleries.')
    }
  }

  const list = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const query = {
        tagId: queryNumber(req.query.tagId),
        q: typeof req.query.q === 'string' ? req.query.q : undefined,
        sort: req.query.sort as GallerySort | undefined,
        kind: req.query.kind as GalleryKind | undefined,
        favorite: req.query.favorite === '1' || req.query.favorite === 'true',
        limit: queryNumber(req.query.limit),
        offset: queryNumber(req.query.offset),
      }
      sendOk(res, {items: repo.list(query), total: repo.count(query)})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while retrieving galleries.')
    }
  }

  const findOne = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const id = idOf(req.params.id)
      if (!id) return sendBadRequest(res, 'Invalid gallery id')
      const gallery = repo.getItem(id)
      if (!gallery) return sendNotFound(res, 'Gallery not found')
      sendOk(res, {gallery})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while retrieving the gallery.')
    }
  }

  const create = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const body = getRequestBody<{title: string; mediaIds?: number[]; tagIds?: number[]}>(req)
      const row = repo.create({title: body.title, kind: 'manual'})
      if (body.mediaIds?.length) {
        repo.addImages(row.id, body.mediaIds)
        const first = repo.listImages(row.id, 1)[0]
        if (first) repo.update(row.id, {coverMediaId: first.mediaId})
      }
      if (body.tagIds?.length) repo.setTags(row.id, body.tagIds)
      sendCreated(res, {gallery: repo.getItem(row.id)})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while creating the gallery.')
    }
  }

  /** One hand-made gallery with every image that carries the tag, linked back to that tag. */
  const fromTag = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const {tagId, title} = getRequestBody<{tagId: number; title?: string}>(req)
      const tag = createTagsRepository(db.drizzle, db.sqlite).findById(tagId)
      if (!tag) return sendNotFound(res, 'Tag not found')
      const mediaIds = repo.listImageMediaIdsByTag(tagId)
      if (!mediaIds.length) return sendBadRequest(res, 'No images carry this tag.')
      const row = repo.create({
        title: title?.trim() || String(tag.name ?? '').trim() || `#${tagId}`,
        kind: 'manual',
        coverMediaId: mediaIds[0],
      })
      repo.addImages(row.id, mediaIds)
      repo.setTags(row.id, [tagId])
      sendCreated(res, {gallery: repo.getItem(row.id)})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while creating the gallery.')
    }
  }

  const update = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const id = idOf(req.params.id)
      if (!id) return sendBadRequest(res, 'Invalid gallery id')
      if (!repo.update(id, getRequestBody<UpdateBody>(req))) return sendNotFound(res, 'Gallery not found')
      sendOk(res, {gallery: repo.getItem(id)})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while updating the gallery.')
    }
  }

  /** Hand-made galleries are deleted; scanned ones are hidden so the next scan does not recreate them. */
  const remove = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const id = idOf(req.params.id)
      if (!id) return sendBadRequest(res, 'Invalid gallery id')
      const row = repo.findById(id)
      if (!row) return sendNotFound(res, 'Gallery not found')
      if (row.kind === 'manual') repo.delete(id)
      else repo.update(id, {hidden: true})
      sendOk(res, {deletedId: id})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while deleting the gallery.')
    }
  }

  const listImages = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const id = idOf(req.params.id)
      if (!id) return sendBadRequest(res, 'Invalid gallery id')
      if (!repo.findById(id)) return sendNotFound(res, 'Gallery not found')
      sendOk(res, {
        images: repo.listImages(id, queryNumber(req.query.limit), queryNumber(req.query.offset)),
        total: repo.countImages(id),
      })
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while retrieving gallery images.')
    }
  }

  const candidates = async (req: ApiRequest, res: ApiResponse) => {
    try {
      sendOk(res, repo.listImageMedia({
        q: typeof req.query.q === 'string' ? req.query.q : undefined,
        tagId: queryNumber(req.query.tagId),
        limit: queryNumber(req.query.limit),
        offset: queryNumber(req.query.offset),
      }))
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while retrieving images.')
    }
  }

  const addImages = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const id = idOf(req.params.id)
      if (!id) return sendBadRequest(res, 'Invalid gallery id')
      const row = repo.findById(id)
      if (!row) return sendNotFound(res, 'Gallery not found')
      if (row.kind !== 'manual') return sendConflict(res)
      const body = getRequestBody<{mediaIds: number[]; applyTags?: boolean}>(req)
      const added = repo.addImages(id, body.mediaIds)
      const tagged = body.applyTags ? applyGalleryTagsToImages(db, id, body.mediaIds).tagged : 0
      sendOk(res, {added, tagged, gallery: repo.getItem(id)})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while adding images.')
    }
  }

  const removeImages = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const id = idOf(req.params.id)
      if (!id) return sendBadRequest(res, 'Invalid gallery id')
      const row = repo.findById(id)
      if (!row) return sendNotFound(res, 'Gallery not found')
      if (row.kind !== 'manual') return sendConflict(res)
      const removed = repo.removeImages(id, getRequestBody<{mediaIds: number[]}>(req).mediaIds)
      sendOk(res, {removed, gallery: repo.getItem(id)})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while removing images.')
    }
  }

  const reorderImages = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const id = idOf(req.params.id)
      if (!id) return sendBadRequest(res, 'Invalid gallery id')
      const row = repo.findById(id)
      if (!row) return sendNotFound(res, 'Gallery not found')
      if (row.kind !== 'manual') return sendConflict(res)
      repo.reorderImages(id, getRequestBody<{mediaIds: number[]}>(req).mediaIds)
      sendOk(res, {gallery: repo.getItem(id)})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while reordering images.')
    }
  }

  /** Explicit "tag the images now": gives every image of the gallery the gallery's tags. */
  const applyTags = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const id = idOf(req.params.id)
      if (!id) return sendBadRequest(res, 'Invalid gallery id')
      if (!repo.findById(id)) return sendNotFound(res, 'Gallery not found')
      sendOk(res, applyGalleryTagsToImages(db, id))
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while tagging images.')
    }
  }

  const setTags = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const id = idOf(req.params.id)
      if (!id) return sendBadRequest(res, 'Invalid gallery id')
      if (!repo.findById(id)) return sendNotFound(res, 'Gallery not found')
      const body = getRequestBody<{tagIds: number[]; applyToImages?: boolean}>(req)
      repo.setTags(id, body.tagIds)
      const tagged = body.applyToImages ? applyGalleryTagsToImages(db, id).tagged : 0
      sendOk(res, {tagged, gallery: repo.getItem(id)})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while updating gallery tags.')
    }
  }

  return {sync, list, candidates, fromTag, findOne, create, update, remove, listImages, addImages, removeImages, reorderImages, applyTags, setTags}
}
