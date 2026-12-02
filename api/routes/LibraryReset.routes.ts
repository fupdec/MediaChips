import type {ApiDb} from '../types/db'
import type {Express} from 'express'
import express from 'express'
import {validateBody} from '../middleware/validateBody'
import {requireHeavyTaskSlot} from '../middleware/heavyTaskSlot'
import {
  LibraryResetMediaRequestSchema,
  LibraryResetTagsRequestSchema,
} from '../../shared/schemas/requests'
import createLibraryResetController from '../controllers/LibraryReset.controller'

export default function registerRoutes(app: Express, db: ApiDb) {
  const LibraryReset = createLibraryResetController(db)
  const router = express.Router()

  router.get('/counts', LibraryReset.getCounts)
  router.post('/media', validateBody(LibraryResetMediaRequestSchema), requireHeavyTaskSlot('libraryReset'), LibraryReset.resetMedia)
  router.post('/tags', validateBody(LibraryResetTagsRequestSchema), requireHeavyTaskSlot('libraryReset'), LibraryReset.resetTags)

  app.use('/api/LibraryReset', router)
}
