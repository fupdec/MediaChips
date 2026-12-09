import type { ApiDb } from '../types/db'
import type { Express } from 'express'
import express from 'express'
import { validateBody, validateQuery } from '../middleware/validateBody'
import {
  DuplicateCategoryRequestSchema,
  EmptyObjectRequestSchema,
  MergeCategoriesRequestSchema,
  MetaWriteRequestSchema,
} from '../../shared/schemas/requests'
import {
  ChipRecipeCatalogFileQuerySchema,
  ExportChipRecipeRequestSchema,
  ImportChipRecipeRequestSchema,
  LibraryProfileSuggestQuerySchema,
} from '../../shared/schemas/chipRecipe'
import createMetaController from '../controllers/Meta.controller'

export default function registerRoutes(app: Express, db: ApiDb) {
  const Meta = createMetaController(db)
  const router = express.Router()

  router.post('/', validateBody(MetaWriteRequestSchema), Meta.create)
  router.get('/', Meta.findAll)
  router.post('/mergeCategories', validateBody(MergeCategoriesRequestSchema), Meta.mergeCategories)
  router.post('/duplicate', validateBody(DuplicateCategoryRequestSchema), Meta.duplicate)
  router.post('/exportChipRecipe', validateBody(ExportChipRecipeRequestSchema), Meta.exportRecipe)
  router.post('/previewChipRecipe', validateBody(ImportChipRecipeRequestSchema), Meta.previewRecipe)
  router.post('/importChipRecipe', validateBody(ImportChipRecipeRequestSchema), Meta.importRecipe)
  router.get('/chipRecipeCatalog', Meta.chipRecipeCatalog)
  router.get(
    '/chipRecipeCatalogFile',
    validateQuery(ChipRecipeCatalogFileQuerySchema),
    Meta.chipRecipeCatalogFile,
  )
  router.get(
    '/libraryProfileSuggest',
    validateQuery(LibraryProfileSuggestQuerySchema),
    Meta.libraryProfileSuggest,
  )
  router.get('/:id', Meta.findOne)
  router.post('/latest', validateBody(EmptyObjectRequestSchema), Meta.findLatest)
  router.put('/:id', validateBody(MetaWriteRequestSchema), Meta.update)
  router.delete('/:id', Meta.deleteOne)

  app.use('/api/Meta', router)
}
