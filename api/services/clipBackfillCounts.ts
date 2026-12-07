import fs from 'fs'
import path from 'path'
import type {ApiDb} from '../types/db'
import {queryAll} from '../db/utils/rawQuery'
import {chunkArray} from '../db/utils/chunk'
import {HttpError} from '../types/errors'
import {readClipBackfillRevision, acknowledgeClipBackfillRevision, type ClipBackfillRevision} from './clipBackfillRevision'

export type ClipBackfillCounts = {total: number; hashed: number; pending: number}
type Row = {id: number; type: string; bytes: number | null; dims: number | null}
type Directory = {name: string; stamp?: string; names: Set<string>; ids: Set<number>}
type State = {
  path: string; model: string; ready: boolean; directories: Directory[]; revision?: ClipBackfillRevision
  contributions: Map<number, boolean>; hashed: number; reconciledAt: number; tail: Promise<unknown>
}
const directories = ['media/videos/grids', 'media/videos/thumbs', 'media/images/thumbs']
const changed = () => new HttpError(409, 'The library changed while counting the AI index. Retry the request.', {code: 'library_changed'})
const fileId = (name: string) => /^(\d+)\.jpg$/i.test(name) ? Number(name.slice(0, -4)) : null

async function stamp(directory: string): Promise<string> {
  try {
    const stat = await fs.promises.stat(directory, {bigint: true})
    return `${stat.dev}:${stat.ino}:${stat.mtimeNs}:${stat.ctimeNs}`
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code === 'ENOENT') return 'missing'
    throw error
  }
}

async function refreshDirectory(root: string, directory: Directory, force: boolean): Promise<Set<number>> {
  const location = path.join(root, directory.name)
  const before = await stamp(location)
  if (!force && before === directory.stamp) return new Set()
  let names: string[] = []
  try { names = await fs.promises.readdir(location) }
  catch (error) { if ((error as NodeJS.ErrnoException).code !== 'ENOENT') throw error }
  if (await stamp(location) !== before) throw changed()
  const next = new Set(names)
  const affected = new Set<number>()
  for (const name of directory.names) {
    const id = fileId(name)
    if (id != null && !next.has(name)) affected.add(id)
  }
  const ids = new Set<number>()
  for (const name of next) {
    const id = fileId(name)
    if (id == null) continue
    ids.add(id)
    if (!directory.names.has(name)) affected.add(id)
  }
  directory.names = next
  directory.ids = ids
  directory.stamp = before
  return affected
}

function hashed(row: Row, inventory: Directory[]): boolean {
  const name = `${row.id}.jpg`
  const expected = row.type === 'image' ? Number(inventory[2].names.has(name))
    : inventory[0].names.has(name) ? 9 : Number(inventory[1].names.has(name))
  const perVector = Math.floor(Number(row.dims)) * 4
  const vectors = !row.bytes || !Number.isFinite(perVector) || perVector <= 0 ? 0 : Math.floor(row.bytes / perVector)
  return vectors >= expected
}

function apply(state: State, id: number, row?: Row) {
  if (state.contributions.get(id)) state.hashed--
  state.contributions.delete(id)
  // Preserve the old scanner's numeric-name union and canonical filename semantics,
  // including a preview in another folder and uppercase/zero-padded names.
  if (row && state.directories.some(directory => directory.ids.has(id))) {
    const ready = hashed(row, state.directories)
    state.contributions.set(id, ready)
    if (ready) state.hashed++
  }
}

function load(db: ApiDb, model: string, ids?: number[]) {
  return queryAll<Row>(db, `SELECT m.id,mt.type,length(e.embedding) AS bytes,e.dims
    FROM media m INNER JOIN mediaTypes mt ON mt.id = m.mediaTypeId
    LEFT JOIN mediaClipEmbeddings e ON e.mediaId = m.id AND e.model = :model
    WHERE mt.type IN ('video','image') ${ids ? 'AND m.id IN (:ids)' : ''}`, {model, ids})
}

/** Incremental counts, with directory inventories and a periodic full safety reconciliation. */
export function createClipBackfillCounter(options: {reconcileMs?: number; now?: () => number} = {}) {
  let states = new WeakMap<object, State>()
  let generation = 0
  const now = options.now ?? Date.now
  const reconcileMs = options.reconcileMs ?? 5 * 60_000

  const refresh = async (db: ApiDb, state: State, force: boolean, expectedGeneration: number): Promise<ClipBackfillCounts> => {
    const assertCurrent = () => { if (!db.sqlite.open || generation !== expectedGeneration) throw changed() }
    for (let attempt = 0; attempt < 3; attempt++) {
      assertCurrent()
      const previous = state.revision
      const full = force || !state.ready || now() - state.reconciledAt >= reconcileMs
      // Install tracking before asynchronous I/O so intervening writes cannot be missed.
      readClipBackfillRevision(db.sqlite)
      let affected: Set<number>
      try {
        const changes = await Promise.allSettled(state.directories.map(directory => refreshDirectory(state.path, directory, full)))
        affected = new Set<number>()
        for (const result of changes) {
          if (result.status === 'rejected') throw result.reason
          for (const id of result.value) affected.add(id)
        }
      } catch (error) {
        state.ready = false
        if (error instanceof HttpError && error.status === 409 && attempt < 2) continue
        throw error
      }
      assertCurrent()
      if (db.sqlite.inTransaction) { state.ready = false; return transactionCounts(db, state.model) }
      const revision = readClipBackfillRevision(db.sqlite)
      const reload = full || !previous || previous.schema !== revision.schema || previous.epoch !== revision.epoch
        || previous.external !== revision.external || previous.value < revision.floor || previous.value < revision.reset
        || previous.value > revision.value
      if (reload) {
        state.contributions.clear()
        state.hashed = 0
        if (state.directories.some(directory => directory.ids.size)) {
          for (const row of load(db, state.model)) apply(state, row.id, row)
        }
      } else {
        for (const {id} of queryAll<{id: number}>(db, 'SELECT id FROM temp.mc_clip_status_changes WHERE revision > :value', {value: previous.value})) {
          affected.add(id)
        }
        for (const ids of chunkArray([...affected])) {
          const rows = new Map(load(db, state.model, ids).map(row => [row.id, row]))
          for (const id of ids) apply(state, id, rows.get(id))
        }
      }
      state.revision = revision
      state.ready = true
      const finalStamps = await Promise.all(state.directories.map(directory => stamp(path.join(state.path, directory.name))))
      assertCurrent()
      if (db.sqlite.inTransaction) { state.ready = false; return transactionCounts(db, state.model) }
      const end = readClipBackfillRevision(db.sqlite)
      if (finalStamps.some((value, i) => value !== state.directories[i].stamp)
        || end.value !== revision.value || end.external !== revision.external || end.schema !== revision.schema || end.epoch !== revision.epoch) continue
      acknowledgeClipBackfillRevision(db.sqlite, revision.value)
      if (full) state.reconciledAt = now()
      return {total: state.contributions.size, hashed: state.hashed, pending: state.contributions.size - state.hashed}
    }
    state.ready = false
    throw changed()
  }

  return {
    clear() { states = new WeakMap(); generation++ },
    get(db: ApiDb, model: string, request: {fresh?: boolean} = {}): Promise<ClipBackfillCounts> {
      if (!db.path) return Promise.resolve({total: 0, hashed: 0, pending: 0})
      // Transaction-local results must not replace a committed cache or consume its journal.
      if (db.sqlite.inTransaction) return transactionCounts(db, model)
      let state = states.get(db.sqlite)
      if (!state || state.path !== db.path || state.model !== model) {
        state = {path: db.path, model, ready: false, contributions: new Map(), hashed: 0, reconciledAt: 0,
          directories: directories.map(name => ({name, names: new Set(), ids: new Set()})), tail: Promise.resolve()}
        states.set(db.sqlite, state)
      }
      const selected = state
      const expected = generation
      const result = selected.tail.catch(() => {}).then(() => db.sqlite.inTransaction ? transactionCounts(db, model) : refresh(db, selected, Boolean(request.fresh), expected))
      selected.tail = result.catch(error => { selected.ready = false; throw error })
      // Keep a handled tail while returning the original rejection to the requesting caller.
      void selected.tail.catch(() => {})
      return result
    },
  }
}

async function transactionCounts(db: ApiDb, model: string): Promise<ClipBackfillCounts> {
  const inventory = directories.map(name => ({name, names: new Set<string>(), ids: new Set<number>()}))
  await Promise.all(inventory.map(directory => refreshDirectory(db.path!, directory, true)))
  if (!inventory.some(directory => directory.ids.size)) return {total: 0, hashed: 0, pending: 0}
  let total = 0, ready = 0
  for (const row of load(db, model)) {
    if (!inventory.some(directory => directory.ids.has(row.id))) continue
    total++
    if (hashed(row, inventory)) ready++
  }
  return {total, hashed: ready, pending: total - ready}
}
