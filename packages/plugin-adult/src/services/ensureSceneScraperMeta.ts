import { typedApi } from '@/services/typedApi'
import SceneScraperFields from '../assets/SceneScraperFields'
import type { Meta } from '@/types/stores'
import type { AssignedMeta } from '@shared/entities/meta'

export interface ScraperFieldTemplate {
  name: string
  type: string
  key: string
}

export interface EnsureSceneScraperMetaResult {
  createdFields: number
  pinnedFields: number
  mappedFields: number
}

export type BindExistingSceneScraperMetaResult =
  | {bound: true; pinnedFields: number; mappedFields: number}
  | {bound: false; missingKeys: string[]}

type TranslateFn = (key: string, fallback?: string) => string

const DEFAULT_ICON_BY_FIELD: Record<string, string> = {
  release_date: 'calendar-outline',
  studio: 'domain',
  performers: 'account-group',
  tags: 'tag-multiple-outline',
}

const DEFAULT_ICON_BY_TYPE: Record<string, string> = {
  array: 'tag-multiple-outline',
  string: 'text',
  number: 'numeric',
  date: 'calendar-outline',
  boolean: 'checkbox-marked-outline',
  rating: 'star-outline',
}

/** Common library names users already have (EN/RU) for each scraper slot. */
const FIELD_NAME_ALIASES: Record<string, string[]> = {
  release_date: [
    'release date',
    'release',
    'date',
    'дата релиза',
    'релиз',
    'дата',
  ],
  studio: [
    'studio',
    'studios',
    'website',
    'websites',
    'site',
    'sites',
    'студия',
    'студии',
    'сайт',
    'сайты',
  ],
  performers: [
    'performers',
    'performer',
    'actors',
    'actor',
    'actresses',
    'actress',
    'girls',
    'girl',
    'people',
    'исполнители',
    'исполнитель',
    'актёры',
    'актеры',
    'актрисы',
    'девушки',
  ],
  tags: [
    'tags',
    'tag',
    'теги',
    'тег',
  ],
}

function normalizeName(value: unknown): string {
  return String(value || '').trim().toLowerCase()
}

function iconForField(field: ScraperFieldTemplate): string {
  return DEFAULT_ICON_BY_FIELD[field.key] || DEFAULT_ICON_BY_TYPE[field.type] || 'shape'
}

export function getSceneScraperFieldTemplates(): ScraperFieldTemplate[] {
  return (SceneScraperFields as ScraperFieldTemplate[]).map((field) => ({...field}))
}

function findMetaByNameAndType(
  metas: Meta[],
  name: string,
  type: string,
): Meta | undefined {
  const targetName = normalizeName(name)
  if (!targetName) return undefined
  return metas.find(
    (meta) => meta.type === type && normalizeName(meta.name) === targetName,
  )
}

function getFieldLookupNames(
  field: ScraperFieldTemplate,
  t: TranslateFn,
): string[] {
  const names = [
    t(`scene_scraper.fields.${field.key}`, field.name),
    field.name,
    ...(FIELD_NAME_ALIASES[field.key] || []),
  ]
  const seen = new Set<string>()
  const unique: string[] = []
  for (const name of names) {
    const key = normalizeName(name)
    if (!key || seen.has(key)) continue
    seen.add(key)
    unique.push(name)
  }
  return unique
}

/**
 * Prefer an already-pinned meta of the right type whose name matches
 * localized/English/alias names. Falls back to any matching meta, then
 * the performer-category scraper flag for the performers slot.
 * Pass `pinnedOnly: true` for silent auto-bind so we never invent mappings
 * from unrelated unpinned library fields.
 */
export function findMetaForSceneField(
  metas: Meta[],
  field: ScraperFieldTemplate,
  t: TranslateFn,
  options: {
    preferMetaIds?: Iterable<number>
    excludeMetaIds?: Iterable<number>
    pinnedOnly?: boolean
  } = {},
): Meta | undefined {
  const prefer = new Set(
    [...(options.preferMetaIds || [])]
      .map((id) => Number(id))
      .filter((id) => Number.isFinite(id) && id > 0),
  )
  const exclude = new Set(
    [...(options.excludeMetaIds || [])]
      .map((id) => Number(id))
      .filter((id) => Number.isFinite(id) && id > 0),
  )
  const pinnedOnly = Boolean(options.pinnedOnly)

  const candidates = metas.filter((meta) => {
    if (meta.type !== field.type) return false
    const id = Number(meta.id)
    if (!Number.isFinite(id) || id <= 0) return false
    if (exclude.has(id)) return false
    if (pinnedOnly && prefer.size && !prefer.has(id)) return false
    return true
  })

  const lookupNames = getFieldLookupNames(field, t)

  const matchByName = (pool: Meta[]): Meta | undefined => {
    for (const name of lookupNames) {
      const found = findMetaByNameAndType(pool, name, field.type)
      if (found) return found
    }
    return undefined
  }

  if (prefer.size) {
    const pinnedPool = candidates.filter((meta) => prefer.has(Number(meta.id)))
    const pinnedMatch = matchByName(pinnedPool)
    if (pinnedMatch) return pinnedMatch
    if (pinnedOnly) {
      if (field.key === 'performers') {
        return pinnedPool.find((meta) => Boolean(meta.scraper))
      }
      return undefined
    }
  } else if (pinnedOnly) {
    return undefined
  }

  const globalMatch = matchByName(candidates)
  if (globalMatch) return globalMatch

  if (field.key === 'performers') {
    const pinnedPerformer = candidates.find(
      (meta) => prefer.has(Number(meta.id)) && Boolean(meta.scraper),
    )
    if (pinnedPerformer) return pinnedPerformer
    return candidates.find((meta) => Boolean(meta.scraper))
  }

  return undefined
}

async function ensureSceneFieldMeta({
  field,
  allMeta,
  t,
  preferMetaIds,
  excludeMetaIds,
}: {
  field: ScraperFieldTemplate
  allMeta: Meta[]
  t: TranslateFn
  preferMetaIds?: Iterable<number>
  excludeMetaIds?: Iterable<number>
}): Promise<{meta: Meta; created: boolean; metas: Meta[]}> {
  const existing = findMetaForSceneField(allMeta, field, t, {
    preferMetaIds,
    excludeMetaIds,
  })
  if (existing) {
    return {meta: existing, created: false, metas: allMeta}
  }

  const name = t(`scene_scraper.fields.${field.key}`, field.name)
  const created = await typedApi.createMeta({
    type: field.type,
    name,
    icon: iconForField(field),
    ...(field.type === 'array'
      ? {
        pageSetting: {page: 1},
        ...(field.key === 'performers'
          ? {
            scraper: true,
            rating: true,
            favorite: true,
            synonyms: true,
            country: true,
          }
          : {}),
      }
      : {}),
  })

  const meta = created.data
  if (!meta?.id) {
    throw new Error(`Failed to create metadata field "${name}"`)
  }

  return {
    meta,
    created: true,
    metas: [...allMeta, meta],
  }
}

async function loadMediaTypeAssignments(mediaTypeId: number): Promise<{
  allMeta: Meta[]
  assigned: AssignedMeta[]
  assignedByMetaId: Map<number, AssignedMeta>
  pinnedMetaIds: number[]
}> {
  const metaResponse = await typedApi.getMeta()
  const allMeta = metaResponse.data || []
  const assignedResponse = await typedApi.getAssignedMetaForMediaType(mediaTypeId)
  const assigned: AssignedMeta[] = assignedResponse.data || []
  const assignedByMetaId = new Map(
    assigned
      .filter((row) => row.metaId != null)
      .map((row) => [Number(row.metaId), row]),
  )
  return {
    allMeta,
    assigned,
    assignedByMetaId,
    pinnedMetaIds: [...assignedByMetaId.keys()],
  }
}

async function pinAndMapField({
  field,
  meta,
  mediaTypeId,
  assignedByMetaId,
  pinnedMetaIds,
  order,
}: {
  field: ScraperFieldTemplate
  meta: Meta
  mediaTypeId: number
  assignedByMetaId: Map<number, AssignedMeta>
  pinnedMetaIds: number[]
  order: number
}): Promise<{pinned: boolean; mapped: boolean; order: number}> {
  const metaId = Number(meta.id)
  let pinned = false
  let mapped = false
  let nextOrder = order

  let assignment = assignedByMetaId.get(metaId)
  if (!assignment) {
    await typedApi.pinMetaToMediaType({
      metaId,
      mediaTypeId,
      order: nextOrder,
    })
    nextOrder += 1
    pinned = true
    assignment = {
      metaId,
      mediaTypeId,
      scraper: null,
    }
    assignedByMetaId.set(metaId, assignment)
    pinnedMetaIds.push(metaId)
  }

  if (assignment.scraper !== field.key) {
    await typedApi.updateMetaInMediaTypeAssignment({
      metaId,
      mediaTypeId,
      data: {scraper: field.key},
    })
    assignment.scraper = field.key
    mapped = true
  }

  return {pinned, mapped, order: nextOrder}
}

/**
 * Silent auto-bind for scene scraper: only among metas already pinned to the
 * media type, and only when every scraper slot can be matched. Partial /
 * ambiguous matches stay unbound so we do not scrape into the wrong fields.
 * Does not create or newly pin fields from the global catalog.
 */
export async function bindExistingSceneScraperMeta({
  mediaTypeId,
  t,
}: {
  mediaTypeId: number
  t: TranslateFn
}): Promise<BindExistingSceneScraperMetaResult> {
  if (!Number.isFinite(mediaTypeId) || mediaTypeId <= 0) {
    throw new Error('mediaTypeId is required')
  }

  const {allMeta, assigned, assignedByMetaId, pinnedMetaIds} =
    await loadMediaTypeAssignments(mediaTypeId)
  if (!pinnedMetaIds.length) {
    return {
      bound: false,
      missingKeys: getSceneScraperFieldTemplates().map((field) => field.key),
    }
  }

  const usedMetaIds = new Set<number>()
  const plan: Array<{field: ScraperFieldTemplate; meta: Meta}> = []
  const missingKeys: string[] = []

  for (const field of getSceneScraperFieldTemplates()) {
    const meta = findMetaForSceneField(allMeta, field, t, {
      preferMetaIds: pinnedMetaIds,
      excludeMetaIds: usedMetaIds,
      pinnedOnly: true,
    })
    if (!meta?.id) {
      missingKeys.push(field.key)
      continue
    }
    usedMetaIds.add(Number(meta.id))
    plan.push({field, meta})
  }

  // Require the full slot set before writing any scraper keys.
  if (missingKeys.length || plan.length !== getSceneScraperFieldTemplates().length) {
    return {bound: false, missingKeys}
  }

  let pinnedFields = 0
  let mappedFields = 0
  let order = assigned.length

  for (const {field, meta} of plan) {
    const result = await pinAndMapField({
      field,
      meta,
      mediaTypeId,
      assignedByMetaId,
      pinnedMetaIds,
      order,
    })
    order = result.order
    if (result.pinned) pinnedFields += 1
    if (result.mapped) mappedFields += 1
  }

  return {bound: true, pinnedFields, mappedFields}
}

/**
 * Creates SceneScraperFields meta (if needed), pins them to the video media type,
 * and maps scraper keys. Idempotent for existing fields.
 * Prefers already-pinned categories (Tags, Girls, Websites, …) over creating duplicates.
 */
export async function ensureSceneScraperMeta({
  mediaTypeId,
  t,
}: {
  mediaTypeId: number
  t: TranslateFn
}): Promise<EnsureSceneScraperMetaResult> {
  if (!Number.isFinite(mediaTypeId) || mediaTypeId <= 0) {
    throw new Error('mediaTypeId is required')
  }

  const loaded = await loadMediaTypeAssignments(mediaTypeId)
  let allMeta = loaded.allMeta
  const {assigned, assignedByMetaId, pinnedMetaIds} = loaded
  const usedMetaIds = new Set<number>()

  let createdFields = 0
  let pinnedFields = 0
  let mappedFields = 0
  let order = assigned.length

  for (const field of getSceneScraperFieldTemplates()) {
    const {meta, created, metas} = await ensureSceneFieldMeta({
      field,
      allMeta,
      t,
      preferMetaIds: pinnedMetaIds,
      excludeMetaIds: usedMetaIds,
    })
    allMeta = metas
    if (created) createdFields += 1

    const metaId = Number(meta.id)
    usedMetaIds.add(metaId)

    const result = await pinAndMapField({
      field,
      meta,
      mediaTypeId,
      assignedByMetaId,
      pinnedMetaIds,
      order,
    })
    order = result.order
    if (result.pinned) pinnedFields += 1
    if (result.mapped) mappedFields += 1
  }

  return {
    createdFields,
    pinnedFields,
    mappedFields,
  }
}
