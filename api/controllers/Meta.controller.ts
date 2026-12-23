import type { ApiDb } from '../types/db'
import { paramString, sendBadRequest, sendControllerError, sendCreated, sendOk } from '../types/errors'
import type { ApiRequest, ApiResponse } from '../types/http'
import { getRequestBody } from '../types/http'
import type { Meta, MetaWritePayload } from '@shared/entities/meta'
import type { DuplicateCategoryPayload, MergeCategoriesPayload } from '@shared/api/payloads'
import { createMetaRepository } from '../db/repositories/meta'
import { createMetaInMediaTypesRepository } from '../db/repositories/metaInMediaTypes'
import { createPinnedMetaRepository } from '../db/repositories/pinnedMeta'
import { mergeTagCategories } from '../services/metaCategoryMerge'
import {snapshotBeforeRisk} from '../services/librarySnapshots'
import { duplicateTagCategory } from '../services/metaCategoryDuplicate'
import { applyMeasurementUnitChange } from '../services/measurementUnitChange'
import { rerenderCategorySlots } from '../services/tagCovers'
import {
  chipRecipeDiscordInfo,
  exportChipRecipe,
  fetchChipRecipeCatalog,
  fetchChipRecipeFromCatalog,
  importChipRecipe,
  previewChipRecipe,
} from '../services/chipRecipe'
import {suggestLibraryProfile} from '../services/libraryProfileSuggest'
import { validatePathRegex } from '../../shared/pathParser/regexMeta'
import {
  assertNewMetaParent,
  parseOptionalParentId,
  reparentMeta,
} from '../services/tagCategoryTree'
import fs from 'fs'
import path from 'path'

function validateMetaPathRegex(body: MetaWritePayload): string | null {
  const pattern = body.pathRegex
  if (pattern == null || String(pattern).trim() === '') return null
  const result = validatePathRegex(String(pattern))
  return result.ok ? null : result.message
}

export default function (db: ApiDb) {
  const metaRepo = createMetaRepository(db.drizzle)
  const metaInMediaTypesRepo = createMetaInMediaTypesRepository(db.drizzle)
  const pinnedMetaRepo = createPinnedMetaRepository(db.drizzle)
  const metaFolder = path.join(db.path ?? '', 'meta')

  const create = function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<MetaWritePayload>(req)
      const pathRegexError = validateMetaPathRegex(body)
      if (pathRegexError) {
        return sendBadRequest(res, pathRegexError)
      }
      const parentMetaId = Object.prototype.hasOwnProperty.call(body, 'parentMetaId')
        ? parseOptionalParentId(body.parentMetaId)
        : undefined
      if (parentMetaId) {
        db.drizzle.transaction((tx) => {
          assertNewMetaParent(tx, parentMetaId)
        })
        body.parentMetaId = parentMetaId
      }
      const data = metaRepo.create(body as Record<string, unknown>)

      if (data.type === 'array') {
        const dir = path.join(metaFolder, String(data.id))
        if (!fs.existsSync(dir)) fs.mkdirSync(dir, {recursive: true})
        metaRepo.ensureArrayMetaResources(data.id)
      }

      sendCreated(res, data)
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while performing query.')
    }
  }

  const findAll = function (req: ApiRequest, res: ApiResponse) {
    try {
      const data = metaRepo.findAll()
      sendOk(res, data)
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while performing query.')
    }
  }

  const findOne = function (req: ApiRequest, res: ApiResponse) {
    try {
      const data = metaRepo.findById(Number(req.params.id)) ?? null
      sendOk(res, data as Meta | null)
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while performing query.')
    }
  }

  const findLatest = function (req: ApiRequest, res: ApiResponse) {
    try {
      const data = metaRepo.findLatest(1)
      sendOk(res, data)
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while performing query.')
    }
  }

  const update = function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<MetaWritePayload>(req)
      const pathRegexError = validateMetaPathRegex(body)
      if (pathRegexError) {
        return sendBadRequest(res, pathRegexError)
      }
      const metaId = parseInt(paramString(req.params.id), 10)
      if (Object.prototype.hasOwnProperty.call(body, 'parentMetaId')) {
        const parentMetaId = parseOptionalParentId(body.parentMetaId)
        db.drizzle.transaction((tx) => {
          reparentMeta(tx, metaId, parentMetaId ?? null)
        })
        delete body.parentMetaId
      }
      const ratioBefore = Object.prototype.hasOwnProperty.call(body, 'imageAspectRatio')
        ? (db.sqlite.prepare('SELECT imageAspectRatio FROM meta WHERE id = ?').get(metaId) as {imageAspectRatio: number | null} | undefined)?.imageAspectRatio
        : undefined
      // The new unit and the converted values belong together: stopping halfway would mix units.
      const conversion = db.sqlite.transaction(() => {
        const result = Object.prototype.hasOwnProperty.call(body, 'measurementUnit')
          ? applyMeasurementUnitChange(db.drizzle, metaId, body.measurementUnit)
          : null
        metaRepo.updateById(metaId, body as Record<string, unknown>)
        return result
      })()
      // Main images made from a photo are cut again for the new card shape; the others keep their file.
      if (ratioBefore !== undefined && Number(ratioBefore) !== Number(body.imageAspectRatio)) {
        void rerenderCategorySlots(db, metaId).catch(() => undefined)
      }
      sendOk(res, conversion ? {conversion} : {})
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while performing query.')
    }
  }

  const mergeCategories = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<MergeCategoriesPayload>(req)
      await snapshotBeforeRisk(db.path, 'merge')
      const result = await mergeTagCategories(db, {
        survivorId: Number(body.survivorId),
        sourceIds: Array.isArray(body.sourceIds) ? body.sourceIds : [],
      })
      sendOk(res, result)
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while merging categories.')
    }
  }

  const duplicate = function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<DuplicateCategoryPayload>(req)
      const result = duplicateTagCategory(db, {
        id: Number(body.id),
        name: body.name,
      })
      sendCreated(res, result)
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while duplicating category.')
    }
  }

  const deleteOne = function (req: ApiRequest, res: ApiResponse) {
    try {
      const id = Number(req.params.id)
      // The id also names a folder that is removed recursively, so anything but a plain
      // positive integer (e.g. ".." or "../x") must never get that far.
      if (!Number.isInteger(id) || id <= 0) {
        return sendBadRequest(res, 'Invalid category id')
      }
      metaInMediaTypesRepo.deleteByMetaId(id)
      pinnedMetaRepo.deleteByMetaId(id)
      metaRepo.deleteById(id)
      const dir = path.join(metaFolder, String(id))
      fs.rmSync(dir, {
        recursive: true,
        force: true
      })
      sendOk(res)
    } catch (err) {
      sendControllerError(res, err, "Some error occurred while performing query.")
    }
  }

  const exportRecipe = function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<{
        metaIds?: Array<number | string>
        name?: string
        id?: string
        description?: string
        author?: string
        category?: string
        sfw?: boolean
        includeTags?: boolean
      }>(req)
      const recipe = exportChipRecipe(db, {
        metaIds: body.metaIds,
        name: String(body.name || ''),
        id: body.id,
        description: body.description,
        author: body.author,
        category: body.category,
        sfw: body.sfw,
        includeTags: body.includeTags,
      })
      sendOk(res, recipe)
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while exporting chip recipe.')
    }
  }

  const previewRecipe = function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<{recipe?: unknown}>(req)
      const result = previewChipRecipe(db, body.recipe)
      sendOk(res, result)
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while previewing chip recipe.')
    }
  }

  const importRecipe = function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<{recipe?: unknown}>(req)
      const result = importChipRecipe(db, body.recipe)
      sendOk(res, result)
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while importing chip recipe.')
    }
  }

  const chipRecipeCatalog = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const catalog = await fetchChipRecipeCatalog()
      sendOk(res, {
        ...catalog,
        discord: chipRecipeDiscordInfo(),
      })
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while fetching chip recipe catalog.')
    }
  }

  const chipRecipeCatalogFile = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const relativePath = String(req.query.path || '')
      const recipe = await fetchChipRecipeFromCatalog(relativePath)
      sendOk(res, recipe)
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while fetching chip recipe file.')
    }
  }

  const libraryProfileSuggest = function (req: ApiRequest, res: ApiResponse) {
    try {
      const sourceHint = typeof req.query.sourceHint === 'string' ? req.query.sourceHint : undefined
      const adultRaw = typeof req.query.adultUiAvailable === 'string'
        ? req.query.adultUiAvailable
        : undefined
      const adultUiAvailable = adultRaw == null
        ? true
        : !(adultRaw === '0' || adultRaw.toLowerCase() === 'false')
      const addedRaw = req.query.addedCount
      const addedCount = addedRaw == null || addedRaw === ''
        ? undefined
        : Number(addedRaw)
      const result = suggestLibraryProfile(db, {
        sourceHint,
        adultUiAvailable,
        addedCount: Number.isFinite(addedCount) ? addedCount : undefined,
      })
      sendOk(res, result)
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while scoring library profile.')
    }
  }

  return {
    create,
    findAll,
    findOne,
    findLatest,
    update,
    mergeCategories,
    duplicate,
    deleteOne,
    exportRecipe,
    previewRecipe,
    importRecipe,
    chipRecipeCatalog,
    chipRecipeCatalogFile,
    libraryProfileSuggest,
  }
}
