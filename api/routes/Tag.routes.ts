import type { ApiDb } from '../types/db'
import type { Express } from 'express'
import express from 'express'
import { validateBody, validateQuery } from '../middleware/validateBody'
import {
  OpenverseSearchQuerySchema,
  OpenverseImportRequestSchema,
  CreateTagsRequestSchema,
  DeleteEntityOneRequestSchema,
  DuplicateTagRequestSchema,
  EntityUpdateRequestSchema,
  EntityDeleteJobRequestSchema,
  MediaTrashIdsRequestSchema,
  MediaTrashListQuerySchema,
  MergeTagsRequestSchema,
  MoveTagsToCategoryRequestSchema,
  TagItemsRequestSchema,
  TagImageSlotSetRequestSchema,
  TagPhotoAddRequestSchema,
  TagPhotoFromLibraryRequestSchema,
  TagPhotoUpdateRequestSchema,
  TagPhotosReorderRequestSchema,
  TagSortedIdsRequestSchema,
  TagCategoryOrdersRequestSchema,
  TagThumbsRequestSchema,
} from '../../shared/schemas/requests'
import createTagController from '../controllers/Tag.controller'

export default function registerRoutes(app: Express, db: ApiDb) {
  const Tag = createTagController(db)
  const router = express.Router()

  router.post('/', validateBody(CreateTagsRequestSchema), Tag.create)
  router.get('/count', Tag.getCount)
  router.post('/thumbs', validateBody(TagThumbsRequestSchema), Tag.getThumbs)
  router.post('/merge', validateBody(MergeTagsRequestSchema), Tag.merge)
  router.post('/moveToCategory', validateBody(MoveTagsToCategoryRequestSchema), Tag.moveToCategory)
  router.post('/duplicate', validateBody(DuplicateTagRequestSchema), Tag.duplicate)
  router.get('/trash', validateQuery(MediaTrashListQuerySchema), Tag.listTrash)
  router.post('/deleteJob/start', validateBody(EntityDeleteJobRequestSchema), Tag.startDeleteJob)
  router.post('/trash/restore', validateBody(MediaTrashIdsRequestSchema), Tag.restoreTrash)
  router.post('/trash/purge', validateBody(MediaTrashIdsRequestSchema), Tag.purgeTrash)
  router.post('/trash/purgeExpired', Tag.purgeExpiredTrash)
  router.get('/:id/images', Tag.listImageSlots)
  router.put('/:id/images/:slot', validateBody(TagImageSlotSetRequestSchema), Tag.setImageSlot)
  router.delete('/:id/images/:slot', Tag.clearImageSlot)
  router.get('/openverse/search', validateQuery(OpenverseSearchQuerySchema), Tag.searchOpenverseImages)
  router.post('/:id/photos/openverse', validateBody(OpenverseImportRequestSchema), Tag.importOpenverseImage)
  router.get('/:id/photos', Tag.listPhotos)
  router.post('/:id/photos', validateBody(TagPhotoAddRequestSchema), Tag.addPhoto)
  router.post('/:id/photos/from-library', validateBody(TagPhotoFromLibraryRequestSchema), Tag.addPhotosFromLibrary)
  router.put('/:id/photos/:photoId', validateBody(TagPhotoUpdateRequestSchema), Tag.updatePhoto)
  router.post('/:id/photos/reorder', validateBody(TagPhotosReorderRequestSchema), Tag.reorderPhotos)
  router.delete('/:id/photos/:photoId', Tag.deletePhoto)
  router.get('/:id/cooccurring', Tag.getCooccurring)
  router.get('/:id/assignmentCounts', Tag.getAssignmentCounts)
  router.get('/:id', Tag.findOne)
  router.get('/', Tag.getAll)
  router.post('/items', validateBody(TagItemsRequestSchema), Tag.getAllForItems)
  router.post('/sortedIds', validateBody(TagSortedIdsRequestSchema), Tag.getSortedIds)
  router.post('/categoryOrders', validateBody(TagCategoryOrdersRequestSchema), Tag.getCategoryOrders)
  router.put('/:id', validateBody(EntityUpdateRequestSchema), Tag.update)
  router.post('/deleteOne', validateBody(DeleteEntityOneRequestSchema), Tag.deleteOne)

  app.use('/api/Tag', router)
}
