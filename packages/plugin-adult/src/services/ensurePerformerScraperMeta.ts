import { typedApi } from '@/services/typedApi'
import ScraperFields from '../assets/ScraperFields'
import type { Meta } from '@/types/stores'
import type { AssignedMeta } from '@shared/entities/meta'

export interface ScraperFieldTemplate {
  name: string
  type: string
  key: string
}

export interface EnsurePerformerScraperMetaResult {
  parentMeta: Meta
  createdParent: boolean
  createdFields: number
  pinnedFields: number
  mappedFields: number
}

export type BindExistingPerformerScraperMetaResult =
  | {bound: true; pinnedFields: number; mappedFields: number}
  | {bound: false; missingKeys: string[]}

type TranslateFn = (key: string, fallback?: string) => string

const DEFAULT_ICON_BY_TYPE: Record<string, string> = {
  array: 'tag-multiple-outline',
  string: 'text',
  number: 'numeric',
  date: 'calendar-outline',
  boolean: 'checkbox-marked-outline',
  rating: 'star-outline',
}

function normalizeName(value: unknown): string {
  return String(value || '').trim().toLowerCase()
}

function iconForType(type: string): string {
  return DEFAULT_ICON_BY_TYPE[type] || 'shape'
}

export function getPerformerScraperFieldTemplates(): ScraperFieldTemplate[] {
  return (ScraperFields as ScraperFieldTemplate[]).map((field) => ({...field}))
}

function findMetaByNameAndType(
  metas: Meta[],
  name: string,
  type: string,
): Meta | undefined {
  const targetName = normalizeName(name)
  return metas.find(
    (meta) => meta.type === type && normalizeName(meta.name) === targetName,
  )
}

async function ensureParentPerformerMeta({
  existingParent,
  allMeta,
  t,
}: {
  existingParent?: Meta | null
  allMeta: Meta[]
  t: TranslateFn
}): Promise<{parent: Meta; created: boolean; metas: Meta[]}> {
  if (existingParent?.id) {
    if (!existingParent.scraper) {
      await typedApi.updateMeta(existingParent.id, {scraper: true})
    }
    return {parent: {...existingParent, scraper: true}, created: false, metas: allMeta}
  }

  const parentName = t('scene_scraper.performers', 'Performers')
  const existing = findMetaByNameAndType(allMeta, parentName, 'array')
    || allMeta.find((meta) => meta.type === 'array' && Boolean(meta.scraper))

  if (existing) {
    if (!existing.scraper) {
      await typedApi.updateMeta(existing.id, {scraper: true})
    }
    return {parent: {...existing, scraper: true}, created: false, metas: allMeta}
  }

  const created = await typedApi.createMeta({
    type: 'array',
    name: parentName,
    icon: 'account-group',
    scraper: true,
    rating: true,
    favorite: true,
    synonyms: true,
    country: true,
    pageSetting: {page: 1},
  })

  const parent = created.data
  return {
    parent,
    created: true,
    metas: [...allMeta, parent],
  }
}

async function ensureChildMeta({
  field,
  allMeta,
  t,
}: {
  field: ScraperFieldTemplate
  allMeta: Meta[]
  t: TranslateFn
}): Promise<{meta: Meta; created: boolean; metas: Meta[]}> {
  const name = t(`scraper.fields.${field.key}`, field.name)
  const existing = findMetaByNameAndType(allMeta, name, field.type)
  if (existing) {
    return {meta: existing, created: false, metas: allMeta}
  }

  const created = await typedApi.createMeta({
    type: field.type,
    name,
    icon: iconForType(field.type),
    ...(field.type === 'array' ? {pageSetting: {page: 1}} : {}),
  })

  const meta = created.data
  return {
    meta,
    created: true,
    metas: [...allMeta, meta],
  }
}

async function pinAndMapChildField({
  field,
  meta,
  parentId,
  pinnedByChildId,
  order,
}: {
  field: ScraperFieldTemplate
  meta: Meta
  parentId: number
  pinnedByChildId: Map<number, AssignedMeta>
  order: number
}): Promise<{pinned: boolean; mapped: boolean; order: number}> {
  const childId = Number(meta.id)
  let pinned = false
  let mapped = false
  let nextOrder = order

  let assignment = pinnedByChildId.get(childId)
  if (!assignment) {
    await typedApi.pinChildMeta({
      metaId: parentId,
      pinnedMetaId: childId,
      order: nextOrder,
    })
    nextOrder += 1
    pinned = true
    assignment = {
      metaId: parentId,
      pinnedMetaId: childId,
      scraper: null,
    }
    pinnedByChildId.set(childId, assignment)
  }

  if (assignment.scraper !== field.key) {
    await typedApi.updatePinnedMetaAssignment({
      metaId: parentId,
      pinnedMetaId: childId,
      data: {scraper: field.key},
    })
    assignment.scraper = field.key
    mapped = true
  }

  return {pinned, mapped, order: nextOrder}
}

/**
 * Silent auto-bind for performer scraper: only remap scraper keys on children
 * already pinned under the category, matched by exact localized/English name.
 * Never pins new fields from the global catalog — that would risk scraping
 * into unrelated metadata. Returns `bound: false` when nothing can be remapped.
 */
export async function bindExistingPerformerScraperMeta({
  parentMeta,
  t,
}: {
  parentMeta: Meta
  t: TranslateFn
}): Promise<BindExistingPerformerScraperMetaResult> {
  const parentId = Number(parentMeta.id)
  if (!Number.isFinite(parentId) || parentId <= 0) {
    throw new Error('parentMeta.id is required')
  }

  const metaResponse = await typedApi.getMeta()
  const allMeta = metaResponse.data || []
  const pinnedResponse = await typedApi.getPinnedChildMeta(parentId)
  const pinned: AssignedMeta[] = pinnedResponse.data || []
  const pinnedByChildId = new Map(
    pinned
      .filter((row) => row.pinnedMetaId != null)
      .map((row) => [Number(row.pinnedMetaId), row]),
  )

  if (!pinnedByChildId.size) {
    return {
      bound: false,
      missingKeys: getPerformerScraperFieldTemplates().map((field) => field.key),
    }
  }

  const pinnedMetas = allMeta.filter((meta) => pinnedByChildId.has(Number(meta.id)))
  const usedMetaIds = new Set<number>()
  const plan: Array<{field: ScraperFieldTemplate; meta: Meta}> = []
  const missingKeys: string[] = []

  for (const field of getPerformerScraperFieldTemplates()) {
    const name = t(`scraper.fields.${field.key}`, field.name)
    const meta = findMetaByNameAndType(pinnedMetas, name, field.type)
      || findMetaByNameAndType(pinnedMetas, field.name, field.type)
    if (!meta?.id || usedMetaIds.has(Number(meta.id))) {
      missingKeys.push(field.key)
      continue
    }
    usedMetaIds.add(Number(meta.id))
    plan.push({field, meta})
  }

  // Only remap keys that are still empty — never invent new pins here.
  const toMap = plan.filter((entry) => {
    const assignment = pinnedByChildId.get(Number(entry.meta.id))
    return assignment != null && !assignment.scraper
  })

  if (!toMap.length) {
    return {bound: false, missingKeys}
  }

  if (!parentMeta.scraper) {
    await typedApi.updateMeta(parentId, {scraper: true})
  }

  let mappedFields = 0
  for (const {field, meta} of toMap) {
    const childId = Number(meta.id)
    await typedApi.updatePinnedMetaAssignment({
      metaId: parentId,
      pinnedMetaId: childId,
      data: {scraper: field.key},
    })
    const assignment = pinnedByChildId.get(childId)
    if (assignment) assignment.scraper = field.key
    mappedFields += 1
  }

  return {bound: true, pinnedFields: 0, mappedFields}
}

/**
 * Creates the Performers tag category (if needed), all ScraperFields child meta,
 * pins them under the parent, and maps scraper keys. Idempotent for existing fields.
 */
export async function ensurePerformerScraperMeta({
  parentMeta,
  mediaTypeId,
  t,
}: {
  parentMeta?: Meta | null
  mediaTypeId?: number | null
  t: TranslateFn
}): Promise<EnsurePerformerScraperMetaResult> {
  const metaResponse = await typedApi.getMeta()
  let allMeta = metaResponse.data || []

  const {parent, created: createdParent, metas: afterParent} = await ensureParentPerformerMeta({
    existingParent: parentMeta,
    allMeta,
    t,
  })
  allMeta = afterParent

  // Mark this category as the active performer scraper target.
  for (const item of allMeta) {
    if (item.type !== 'array') continue
    if (item.id === parent.id) continue
    if (!item.scraper) continue
    await typedApi.updateMeta(item.id, {scraper: false})
  }
  await typedApi.updateMeta(parent.id, {scraper: true})

  if (mediaTypeId) {
    const assigned = await typedApi.getAssignedMetaForMediaType(mediaTypeId)
    const alreadyLinked = (assigned.data || []).some(
      (row) => Number(row.metaId) === Number(parent.id),
    )
    if (!alreadyLinked) {
      await typedApi.pinMetaToMediaType({
        metaId: parent.id,
        mediaTypeId,
        order: (assigned.data || []).length,
      })
    }
  }

  const pinnedResponse = await typedApi.getPinnedChildMeta(parent.id)
  const pinned: AssignedMeta[] = pinnedResponse.data || []
  const pinnedByChildId = new Map(
    pinned
      .filter((row) => row.pinnedMetaId != null)
      .map((row) => [Number(row.pinnedMetaId), row]),
  )

  let createdFields = 0
  let pinnedFields = 0
  let mappedFields = 0
  let order = pinned.length

  for (const field of getPerformerScraperFieldTemplates()) {
    const {meta, created, metas} = await ensureChildMeta({field, allMeta, t})
    allMeta = metas
    if (created) createdFields += 1

    const result = await pinAndMapChildField({
      field,
      meta,
      parentId: Number(parent.id),
      pinnedByChildId,
      order,
    })
    order = result.order
    if (result.pinned) pinnedFields += 1
    if (result.mapped) mappedFields += 1
  }

  return {
    parentMeta: {...parent, scraper: true},
    createdParent,
    createdFields,
    pinnedFields,
    mappedFields,
  }
}
