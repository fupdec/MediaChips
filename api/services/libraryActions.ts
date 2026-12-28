import fs from 'node:fs'
import path from 'node:path'
import type {ApiDb, FilterLike} from '../types/db'
import type {BulkMetaEditOptions, MetaEditChange, PresetEditChange} from '../types/bulkMetaEdit'
import {EXCLUSIVE_STEPS, type LibraryActionPreview, type LibraryActionResult, type LibraryActionScope,
  type LibraryActionSkipReason, type LibraryActionStep} from '../../shared/libraryActions'
import {OriginalOperationSchema, type OriginalOperation} from '../../shared/originalOperations'
import {cleanName, fillFolderTemplate, fillNameTemplate, plainWords, safeFileName, titleCase, type NameCard} from '../../shared/libraryActionNames'
import {queryAll} from '../db/utils/rawQuery'
import {applyBulkMetaEdits} from './bulkMetaEdit'
import {loadFilteredMediaIds} from './mediaItemsLoader'
import {findMediaByText} from './mediaTextSearch'
import {createPendingActions} from './pendingActions'
import {createLocalOriginalPathCheck} from './originals/localPathAccess'

type CardsAction = Extract<LibraryActionResult, {kind: 'cards'}>['action']
type PreparedAction =
  | {type: 'metadata'; edits: BulkMetaEditOptions[]}
  | {type: 'files'; operations: OriginalOperation[]}
  | {type: 'cards'; action: CardsAction; ids: number[]}

/** Each file is checked on disk and becomes a journal entry. */
const MAX_FILES = 5000
const PREVIEW_ITEMS = 50
const MAX_TAG_WORDS = 6
const pending = createPendingActions<PreparedAction>()

const fail = (message: string, status = 400) => Object.assign(new Error(message), {status})
const inJson = (column: string) => `${column} IN (SELECT value FROM json_each(:json))`
const ACTIVE_TAG = `(tags.deletedAt IS NULL OR tags.deletedAt = '')`
const ACTIVE_MEDIA = `(media.deletedAt IS NULL OR media.deletedAt = '')`

export async function findLibraryActionCards(db: ApiDb, scope: LibraryActionScope): Promise<{ids: number[]; searchedFor?: string}> {
  const filters = scope.filters.map((filter) => ({...filter, active: true})) as FilterLike[]
  const {ids: found} = await loadFilteredMediaIds(db, {
    mediaTypeId: scope.mediaTypeId, filters, filtersJoin: scope.filtersJoin, sortBy: 'name', direction: 'asc', skipTotals: true,
  })
  let ids = found.map(Number)
  if (scope.ids) {
    const only = new Set(scope.ids)
    ids = ids.filter((id) => only.has(id))
  }
  const text = scope.text?.trim()
  if (!text) return {ids}
  const matched = findMediaByText(db, text)
  const byText = new Set(matched.ids)
  return {ids: ids.filter((id) => byText.has(id)), searchedFor: matched.similar}
}

type MetaRow = {id: number; type: string; ratingMax?: number}

function requireMeta(db: ApiDb, metaId: number): MetaRow {
  const meta = queryAll<MetaRow>(db, 'SELECT id, type FROM meta WHERE id = :metaId', {metaId})[0]
  if (!meta) throw fail('This field no longer exists.', 404)
  return meta
}

/** One bulk edit per distinct set of cards; `changed` is what the user is told. */
class EditPlan {
  readonly edits: BulkMetaEditOptions[] = []
  readonly changed = new Set<number>()
  readonly notes = new Map<number, string[]>()

  add(ids: number[], change: {changes?: MetaEditChange[]; presetChanges?: PresetEditChange[]}, note?: string) {
    if (!ids.length) return
    this.edits.push({itemType: 'media', itemIds: ids, changes: change.changes || [], presetChanges: change.presetChanges || []})
    for (const id of ids) {
      this.changed.add(id)
      if (note) this.notes.set(id, [...(this.notes.get(id) || []), note])
    }
  }
}

function planMeta(db: ApiDb, plan: EditPlan, ids: number[], step: Extract<LibraryActionStep, {kind: 'meta'}>) {
  const meta = requireMeta(db, step.metaId)
  const {editType} = step
  if (meta.type !== 'array') {
    if (editType > 2) throw fail('Tags can only be added to or removed from a tag field.')
    if (editType === 2 && (step.value == null || step.value === '')) throw fail('Enter a value for the field.')
    plan.add(ids, {changes: [{metaId: meta.id, metaType: meta.type, editType, value: step.value}]})
    return
  }
  const requested = [...new Set((Array.isArray(step.value) ? step.value : []).map(Number))]
  if (editType !== 1) {
    if (!requested.length) throw fail('Choose at least one tag.')
    const existing = queryAll(db, `SELECT id FROM tags WHERE metaId = :metaId AND ${inJson('id')} AND ${ACTIVE_TAG}`,
      {metaId: meta.id, json: JSON.stringify(requested)})
    if (existing.length !== requested.length) throw fail('Some of the chosen tags no longer exist.', 409)
  }
  const current = new Map<number, Set<number>>()
  for (const row of queryAll<{mediaId: number; tagId: number}>(db,
    `SELECT mediaId, tagId FROM tagsInMedia WHERE metaId = :metaId AND ${inJson('mediaId')}`, {metaId: meta.id, json: JSON.stringify(ids)})) {
    const tags = current.get(row.mediaId)
    if (tags) tags.add(row.tagId)
    else current.set(row.mediaId, new Set([row.tagId]))
  }
  plan.add(ids.filter((id) => {
    const tags = current.get(id) ?? new Set<number>()
    if (editType === 1) return tags.size > 0
    if (editType === 2) return tags.size !== requested.length || requested.some((tag) => !tags.has(tag))
    return requested.some((tag) => editType === 3 ? !tags.has(tag) : tags.has(tag))
  }), {changes: [{metaId: meta.id, metaType: 'array', editType, value: requested}]})
}

type CardRow = {
  id: number; name: string | null; path: string; rating: number | null; favorite: number | null
  mediaCreatedAt: string | null; width: number | null; height: number | null
}

function loadCards(db: ApiDb, ids: number[]): CardRow[] {
  const byId = new Map(queryAll<CardRow>(db, `
    SELECT media.id, media.name, media.path, media.rating, media.favorite, media.mediaCreatedAt,
      COALESCE(videoMetadata.width, imageMetadata.width) AS width, COALESCE(videoMetadata.height, imageMetadata.height) AS height
    FROM media LEFT JOIN videoMetadata ON videoMetadata.mediaId = media.id LEFT JOIN imageMetadata ON imageMetadata.mediaId = media.id
    WHERE ${inJson('media.id')} AND ${ACTIVE_MEDIA}
  `, {json: JSON.stringify(ids)}).map((card) => [card.id, card]))
  return ids.flatMap((id) => byId.get(id) ?? [])
}

const isRemote = (file: string) => file.includes('://') || file.includes('!/')

/** Remote paths are URL-encoded. */
function readablePath(file: string): string {
  if (!file.includes('://')) return file
  try { return decodeURIComponent(file) } catch { return file }
}

function planTagsFrom(db: ApiDb, plan: EditPlan, cards: CardRow[], step: Extract<LibraryActionStep, {kind: 'tags_from'}>) {
  const tags = queryAll<{id: number; name: string; synonyms: string | null; metaId: number}>(db, `
    SELECT tags.id, tags.name, tags.synonyms, tags.metaId FROM tags JOIN meta ON meta.id = tags.metaId AND meta.type = 'array'
    WHERE ${ACTIVE_TAG} ${step.metaId ? 'AND tags.metaId = :metaId' : ''}
  `, step.metaId ? {metaId: step.metaId} : {})
  const byName = new Map<string, typeof tags>()
  for (const tag of tags) {
    for (const key of new Set([tag.name, ...String(tag.synonyms || '').split(/[,;\n]/)].map(plainWords))) {
      // One or two letters occur in names by accident.
      if (key.length >= 3) byName.set(key, [...(byName.get(key) || []), tag])
    }
  }
  const linked = new Set(queryAll<{mediaId: number; tagId: number}>(db,
    `SELECT mediaId, tagId FROM tagsInMedia WHERE ${inJson('mediaId')}`, {json: JSON.stringify(cards.map((card) => card.id))})
    .map((row) => `${row.mediaId}:${row.tagId}`))
  const cardsByTag = new Map<number, number[]>()
  for (const card of cards) {
    const file = readablePath(card.path)
    const phrases = new Set<string>()
    if (step.source === 'folder') {
      for (const folder of path.posix.dirname(file.replace(/\\/g, '/')).split('/')) phrases.add(plainWords(folder))
    } else {
      const words = plainWords(`${card.name || path.parse(file).name}`).split(' ')
      for (let start = 0; start < words.length; start += 1) {
        for (let size = 1; size <= MAX_TAG_WORDS && start + size <= words.length; size += 1) phrases.add(words.slice(start, start + size).join(' '))
      }
    }
    for (const phrase of phrases) {
      for (const tag of byName.get(phrase) || []) {
        if (linked.has(`${card.id}:${tag.id}`)) continue
        linked.add(`${card.id}:${tag.id}`)
        const ids = cardsByTag.get(tag.id)
        if (ids) ids.push(card.id)
        else cardsByTag.set(tag.id, [card.id])
      }
    }
  }
  for (const tag of tags) {
    plan.add(cardsByTag.get(tag.id) || [], {changes: [{metaId: tag.metaId, metaType: 'array', editType: 3, value: [tag.id]}]}, tag.name)
  }
}

function planEdits(db: ApiDb, ids: number[], steps: LibraryActionStep[]): EditPlan {
  const plan = new EditPlan()
  const cards = steps.some((step) => step.kind !== 'meta') ? loadCards(db, ids) : []
  for (const step of steps) {
    if (step.kind === 'meta') planMeta(db, plan, ids, step)
    else if (step.kind === 'tags_from') planTagsFrom(db, plan, cards, step)
    else if (step.kind === 'field') {
      const {field, editType} = step
      const value = editType === 1 ? 0 : field === 'favorite' ? Number(Boolean(step.value)) : Number(step.value)
      if (!Number.isFinite(value) || value < 0) throw fail('Enter a value for the field.')
      const changed = field === 'views' ? cards : cards.filter((card) => (Number(card[field]) || 0) !== value)
      plan.add(changed.map((card) => card.id), {presetChanges: [{field, editType, value: field === 'favorite' ? Boolean(value) : value}]})
    } else if (step.kind === 'rating_shift') {
      const byRating = new Map<number, number[]>()
      for (const card of cards) {
        const rating = Number(card.rating) || 0
        const next = Math.min(5, Math.max(0, rating + step.delta))
        if (next === rating) continue
        const cardIds = byRating.get(next)
        if (cardIds) cardIds.push(card.id)
        else byRating.set(next, [card.id])
      }
      for (const [rating, cardIds] of byRating) {
        plan.add(cardIds, {presetChanges: [rating ? {field: 'rating', editType: 2, value: rating} : {field: 'rating', editType: 1}]}, `★ ${rating}`)
      }
    }
  }
  return plan
}

function tagNamesByCategory(db: ApiDb, ids: number[]): Map<number, Map<string, string[]>> {
  const result = new Map<number, Map<string, string[]>>()
  for (const row of queryAll<{mediaId: number; category: string; name: string}>(db, `
    SELECT link.mediaId, meta.name AS category, tags.name FROM tagsInMedia link
    JOIN tags ON tags.id = link.tagId JOIN meta ON meta.id = link.metaId
    WHERE ${inJson('link.mediaId')} AND ${ACTIVE_TAG} ORDER BY tags.name
  `, {json: JSON.stringify(ids)})) {
    const categories = result.get(row.mediaId) ?? new Map<string, string[]>()
    result.set(row.mediaId, categories)
    const key = row.category.toLowerCase()
    categories.set(key, [...(categories.get(key) || []), row.name])
  }
  return result
}

function newStem(step: Extract<LibraryActionStep, {kind: 'rename'}>, card: NameCard, index: number): string {
  switch (step.mode) {
    case 'template': return fillNameTemplate(step.template, card, index)
    case 'replace': return safeFileName(card.stem.split(step.find).join(step.replace))
    case 'clean': return cleanName(card.stem)
    case 'lower': return card.stem.toLowerCase()
    case 'upper': return card.stem.toUpperCase()
    case 'title': return titleCase(card.stem)
  }
}

function planFiles(db: ApiDb, ids: number[], step: Extract<LibraryActionStep, {kind: 'rename' | 'move'}>) {
  if (ids.length > MAX_FILES) throw fail(`At most ${MAX_FILES} files can be changed at once. Narrow the search.`)
  const root = step.kind === 'move' ? path.resolve(step.folder.trim()) : ''
  if (step.kind === 'move' && (!path.isAbsolute(step.folder.trim()) || !fs.statSync(root, {throwIfNoEntry: false})?.isDirectory())) {
    throw fail('The destination folder does not exist.')
  }
  const allowedPath = createLocalOriginalPathCheck(db)
  if (step.kind === 'move' && !allowedPath(root)) {
    throw fail('The destination folder is outside the library.')
  }
  const cards = loadCards(db, ids)
  const tags = tagNamesByCategory(db, ids)
  const operations: OriginalOperation[] = []
  const items: LibraryActionPreview['items'] = []
  const skipped: LibraryActionPreview['skipped'] = {}
  const skip = (reason: LibraryActionSkipReason) => { skipped[reason] = (skipped[reason] || 0) + 1 }
  const targets = new Set<string>()
  cards.forEach((card, index) => {
    if (isRemote(card.path) || !path.isAbsolute(card.path)) return skip('remote')
    const {dir, name: stem, ext, base} = path.parse(card.path)
    const data: NameCard = {id: card.id, stem, folder: path.basename(dir), rating: Number(card.rating) || 0, date: card.mediaCreatedAt,
      width: card.width, height: card.height, tags: tags.get(card.id) ?? new Map()}
    let target: string
    let levels: string[] = []
    if (step.kind === 'rename') {
      const next = newStem(step, data, index)
      if (!next || Buffer.byteLength(next + ext) > 255) return skip('invalid')
      target = path.join(dir, next + ext)
    } else {
      levels = fillFolderTemplate(step.subfolders || '', data, index)
      target = path.join(root, ...levels, base)
    }
    if (target === card.path) return skip('unchanged')
    // Two files of this batch, or a file already there. Another letter case may be the very same file.
    const key = target.toLowerCase()
    if (targets.has(key) || (key !== card.path.toLowerCase() && fs.existsSync(target))) return skip('exists')
    const operation = OriginalOperationSchema.safeParse({
      kind: step.kind, mediaId: card.id, conflict: 'fail', target: {key: target},
      // Creates the subfolders and never follows a link out of the root.
      ...(levels.length && {organize: {root, source: card.path}}),
    })
    if (!operation.success) return skip('invalid')
    targets.add(key)
    operations.push(operation.data)
    if (items.length < PREVIEW_ITEMS) items.push({id: card.id, name: base, to: step.kind === 'rename' ? path.basename(target) : target})
  })
  return {operations, items, skipped}
}

export async function previewLibraryAction(db: ApiDb, scope: LibraryActionScope, steps: LibraryActionStep[]): Promise<LibraryActionPreview> {
  const [first] = steps
  if (steps.length > 1 && steps.some((step) => EXCLUSIVE_STEPS.has(step.kind))) throw fail('This action cannot be combined with others.')
  const {ids, searchedFor} = await findLibraryActionCards(db, scope)
  const base = {matched: ids.length, ...(searchedFor && {searchedFor})}
  const names = (cardIds: number[], notes?: Map<number, string[]>) => loadCards(db, cardIds.slice(0, PREVIEW_ITEMS)).map((card) => ({
    id: card.id, name: card.name || path.basename(readablePath(card.path)), ...(notes?.has(card.id) && {to: notes.get(card.id)!.join(', ')}),
  }))
  if (!ids.length) return {...base, id: null, total: 0, skipped: {}, items: []}

  if (!first || first.kind === 'playlist' || first.kind === 'trash') {
    const action: CardsAction = first ? first.kind as CardsAction : 'show'
    // One click on an empty form must not empty the library.
    if (action === 'trash' && !scope.ids && !scope.filters.length && !scope.text?.trim()) throw fail('Add at least one condition first.')
    return {...base, id: pending.store(db, {type: 'cards', action, ids}), total: ids.length, skipped: {}, items: names(ids)}
  }
  if (first.kind === 'rename' || first.kind === 'move') {
    const {operations, items, skipped} = planFiles(db, ids, first)
    return {...base, id: operations.length ? pending.store(db, {type: 'files', operations}) : null, total: operations.length, skipped, items}
  }
  const plan = planEdits(db, ids, steps)
  const unchanged = ids.length - plan.changed.size
  return {
    ...base,
    id: plan.changed.size ? pending.store(db, {type: 'metadata', edits: plan.edits}) : null,
    total: plan.changed.size,
    skipped: unchanged ? {unchanged} : {},
    items: names(ids.filter((id) => plan.changed.has(id)), plan.notes),
  }
}

/** Runs a previewed action once. */
export async function applyLibraryAction(db: ApiDb, id: string): Promise<LibraryActionResult> {
  const action = pending.take(db, id)
  if (!action) throw fail('This preview is out of date. Check the result again.', 409)
  if (action.type === 'files') return {kind: 'files', operations: action.operations}
  if (action.type === 'cards') return {kind: 'cards', action: action.action, ids: action.ids}
  const all = [...new Set(action.edits.flatMap((edit) => (edit.itemIds || []).map(Number)))]
  // Cards may have been deleted since the preview.
  const alive = new Set(queryAll<{id: number}>(db, `SELECT id FROM media WHERE ${inJson('id')} AND ${ACTIVE_MEDIA}`,
    {json: JSON.stringify(all)}).map((row) => row.id))
  applyBulkMetaEdits(db, action.edits.map((edit) => ({...edit, itemIds: (edit.itemIds || []).filter((item) => alive.has(Number(item)))})))
  return {kind: 'applied', updated: alive.size}
}
