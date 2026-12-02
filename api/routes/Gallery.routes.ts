import type {ApiDb} from '../types/db'
import type {Express} from 'express'
import express from 'express'
import {validateBody, validateQuery} from '../middleware/validateBody'
import {
  GalleryCreateRequestSchema,
  GalleryFromTagRequestSchema,
  GalleryCandidatesQuerySchema,
  GalleryImagesQuerySchema,
  GalleryListQuerySchema,
  GalleryMediaIdsRequestSchema,
  GalleryTagsRequestSchema,
  GalleryUpdateRequestSchema,
} from '../../shared/schemas/requests'
import createGalleryController from '../controllers/Gallery.controller'

export default function registerRoutes(app: Express, db: ApiDb) {
  const Gallery = createGalleryController(db)
  const router = express.Router()

  router.post('/sync', Gallery.sync)
  router.get('/', validateQuery(GalleryListQuerySchema), Gallery.list)
  router.post('/', validateBody(GalleryCreateRequestSchema), Gallery.create)
  router.post('/from-tag', validateBody(GalleryFromTagRequestSchema), Gallery.fromTag)
  router.get('/candidates', validateQuery(GalleryCandidatesQuerySchema), Gallery.candidates)
  router.get('/:id', Gallery.findOne)
  router.put('/:id', validateBody(GalleryUpdateRequestSchema), Gallery.update)
  router.delete('/:id', Gallery.remove)
  router.get('/:id/images', validateQuery(GalleryImagesQuerySchema), Gallery.listImages)
  router.post('/:id/images', validateBody(GalleryMediaIdsRequestSchema), Gallery.addImages)
  router.post('/:id/images/remove', validateBody(GalleryMediaIdsRequestSchema), Gallery.removeImages)
  router.post('/:id/images/reorder', validateBody(GalleryMediaIdsRequestSchema), Gallery.reorderImages)
  router.post('/:id/apply-tags', Gallery.applyTags)
  router.put('/:id/tags', validateBody(GalleryTagsRequestSchema), Gallery.setTags)

  app.use('/api/Gallery', router)
}
