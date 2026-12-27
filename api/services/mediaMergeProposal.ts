import {randomUUID} from 'crypto'
import type {ApiDb} from '../types/db'
import {mergeMediaItems} from './mediaMerge'
import {createMediaRepository} from '../db/repositories/media'

export type MergeProposalCard = {
  id: number
  name: string | null
  path: string
  rating: number | null
  favorite: boolean | null
  copies: string[]
}

export type MergeProposal = {
  id: string
  cardIds: number[]
  versions: string
  state: 'pending' | 'dismissed' | 'merged'
  createdAt: string
  cards: MergeProposalCard[]
  suggestedSurvivorId: number
}

function tableExists(db: ApiDb) {
  return Boolean(db.sqlite.prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'mediaMergeProposals'").get())
}

function sortedIds(ids: number[]) {
  return [...new Set(ids.filter(id => Number.isInteger(id) && id > 0))].sort((a, b) => a - b)
}

function cardVersion(db: ApiDb, id: number) {
  const card = db.sqlite.prepare('SELECT path, filesize, oshash, contentHash FROM media WHERE id = ?').get(id) as
    {path: string; filesize: number; oshash: string | null; contentHash: string | null} | undefined
  if (!card) return ''
  return `${card.path}:${card.filesize}:${card.oshash || ''}:${card.contentHash || ''}`
}

function versionsOf(db: ApiDb, ids: number[]) {
  return ids.map(id => `${id}=${cardVersion(db, id)}`).join('|')
}

function suggestedSurvivor(db: ApiDb, ids: number[]) {
  const rows = ids.map(id => db.sqlite.prepare('SELECT id, rating, favorite, createdAt FROM media WHERE id = ?').get(id) as
    {id: number; rating: number | null; favorite: number | null; createdAt: string} | undefined).filter(Boolean) as
    Array<{id: number; rating: number | null; favorite: number | null; createdAt: string}>
  rows.sort((a, b) => Number(b.favorite) - Number(a.favorite) || Number(b.rating || 0) - Number(a.rating || 0) || a.createdAt.localeCompare(b.createdAt) || a.id - b.id)
  return rows[0]?.id || ids[0]
}

function view(db: ApiDb, row: {id: string; cardIds: string; versions: string; state: MergeProposal['state']; createdAt: string}): MergeProposal {
  const cardIds = JSON.parse(row.cardIds) as number[]
  const repo = createMediaRepository(db.drizzle)
  const cards = cardIds.map(id => {
    const card = repo.findById(id)
    const copies = db.sqlite.prepare('SELECT path FROM verifiedMediaCopies WHERE mediaId = ?').all(id) as {path: string}[]
    return {
      id, name: card?.name || null, path: card?.path || '', rating: card?.rating ?? null,
      favorite: card?.favorite ?? null, copies: copies.map(copy => copy.path),
    }
  }).filter(card => card.path)
  return {...row, cardIds, cards, suggestedSurvivorId: suggestedSurvivor(db, cardIds)}
}

/** Remember a merge proposal. A dismissed pair is offered again only after a version change. */
export function recordMergeProposal(db: ApiDb, rawIds: number[]) {
  if (!tableExists(db)) return null
  const cardIds = sortedIds(rawIds)
  if (cardIds.length < 2) return null
  const versions = versionsOf(db, cardIds)
  const encoded = JSON.stringify(cardIds)
  const existing = db.sqlite.prepare('SELECT * FROM mediaMergeProposals WHERE cardIds = ? AND versions = ?')
    .get(encoded, versions) as {id: string; state: string} | undefined
  if (existing) return existing.id
  const id = randomUUID()
  db.sqlite.prepare('INSERT INTO mediaMergeProposals (id, cardIds, versions, state, createdAt) VALUES (?,?,?,?,?)')
    .run(id, encoded, versions, 'pending', new Date().toISOString())
  return id
}

export function listMergeProposals(db: ApiDb): MergeProposal[] {
  if (!tableExists(db)) return []
  const rows = db.sqlite.prepare("SELECT * FROM mediaMergeProposals WHERE state = 'pending' ORDER BY createdAt DESC").all() as
    Array<{id: string; cardIds: string; versions: string; state: MergeProposal['state']; createdAt: string}>
  return rows.map(row => view(db, row)).filter(row => row.cards.length >= 2)
}

export function dismissMergeProposal(db: ApiDb, id: string) {
  if (!tableExists(db)) return listMergeProposals(db)
  db.sqlite.prepare("UPDATE mediaMergeProposals SET state = 'dismissed' WHERE id = ? AND state = 'pending'").run(id)
  return listMergeProposals(db)
}

export async function confirmMergeProposal(db: ApiDb, id: string, survivorId: number) {
  if (!tableExists(db)) throw Object.assign(new Error('proposal_not_found'), {status: 404})
  const row = db.sqlite.prepare('SELECT * FROM mediaMergeProposals WHERE id = ?').get(id) as
    {id: string; cardIds: string; versions: string; state: string} | undefined
  if (!row || row.state !== 'pending') throw Object.assign(new Error('proposal_not_found'), {status: 404})
  const cardIds = JSON.parse(row.cardIds) as number[]
  if (!cardIds.includes(survivorId)) throw Object.assign(new Error('invalid_survivor'), {status: 400})
  if (versionsOf(db, cardIds) !== row.versions) {
    db.sqlite.prepare("UPDATE mediaMergeProposals SET state = 'dismissed' WHERE id = ?").run(id)
    recordMergeProposal(db, cardIds)
    throw Object.assign(new Error('proposal_changed'), {status: 409})
  }
  const sourceIds = cardIds.filter(cardId => cardId !== survivorId)
  const result = await mergeMediaItems(db, {survivorId, sourceIds, withFile: false})
  db.sqlite.prepare("UPDATE mediaMergeProposals SET state = 'merged' WHERE id = ?").run(id)
  return result
}
