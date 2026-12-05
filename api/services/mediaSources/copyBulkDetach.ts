import {eq, isNull} from 'drizzle-orm'
import type {ApiDb} from '../../types/db'
import {media} from '../../db/schema/media'
import {mediaCopyPreferences, verifiedMediaCopies} from '../../db/schema/mediaCopies'
import type {DetachCopiesQuery, DetachCopiesPreview, DetachCopiesResult, DetachCopyPlanItem} from '../../../shared/mediaCopiesBulk'
import {canonicalPath, detachMediaCopy} from './copies'
import {sourceError} from './context'

export const DETACH_PREVIEW_LIMIT = 500

const normalize = (value: string) => value.trim().replace(/\\/g, '/').replace(/\/+$/, '')
const driveLetter = /^[a-z]:(\/|$)/i

/** Directory-boundary prefix match: `/a/b` covers `/a/b/c.mp4` but not `/a/bc/d.mp4`. Windows drive paths ignore case. */
export function pathUnderPrefix(path: string, prefix: string): boolean {
  const target = normalize(path), root = normalize(prefix)
  if (!root) return false
  const fold = driveLetter.test(root)
  const a = fold ? target.toLowerCase() : target, b = fold ? root.toLowerCase() : root
  return a === b || a.startsWith(b + '/')
}

function plan(db: ApiDb, query: DetachCopiesQuery) {
  const prefix = query.prefix || ''
  if (query.allExceptPrimary ? !query.mediaIds : !normalize(prefix)) throw sourceError('prefix_required', 400)
  const rows = db.drizzle.select({id: verifiedMediaCopies.id, mediaId: verifiedMediaCopies.mediaId, path: verifiedMediaCopies.path,
    availability: verifiedMediaCopies.availability, title: media.name, cardPath: media.path})
    .from(verifiedMediaCopies).innerJoin(media, eq(media.id, verifiedMediaCopies.mediaId)).where(isNull(media.deletedAt)).all()
  const byCard = new Map<number, typeof rows>()
  const scope = query.mediaIds ? new Set(query.mediaIds) : null
  for (const row of rows) {
    if (scope && !scope.has(row.mediaId)) continue
    byCard.set(row.mediaId, [...(byCard.get(row.mediaId) || []), row])
  }
  const preferred = query.allExceptPrimary
    ? new Map(db.drizzle.select().from(mediaCopyPreferences).all().map(row => [row.mediaId, row.copyId]))
    : new Map<number, string>()
  /** The copy the card keeps in "all except primary" mode: the preferred one, else the card's own path, else the first. */
  const primaryOf = (mediaId: number, copies: typeof rows) => copies.find(copy => copy.id === preferred.get(mediaId))
    || copies.find(copy => copy.path === canonicalPath(copy.cardPath)) || copies[0]
  const items: DetachCopyPlanItem[] = []
  let skippedAllMatch = 0
  for (const [mediaId, copies] of byCard) {
    const primary = query.allExceptPrimary ? primaryOf(mediaId, copies) : null
    const matching = copies.filter(copy => (primary ? copy !== primary : pathUnderPrefix(copy.path, prefix))
      && (!query.onlyUnavailable || copy.availability === 'unavailable'))
    if (!matching.length) continue
    const keep = copies.filter(copy => !matching.includes(copy))
    if (!keep.length) { skippedAllMatch += 1; continue }
    items.push({mediaId, title: copies[0].title || '',
      detach: matching.map(copy => ({copyId: copy.id, path: copy.path, availability: copy.availability})),
      keep: keep.map(copy => ({path: copy.path, availability: copy.availability}))})
  }
  items.sort((a, b) => a.mediaId - b.mediaId)
  return {items, skippedAllMatch}
}

export function previewDetachCopies(db: ApiDb, query: DetachCopiesQuery): DetachCopiesPreview {
  const {items, skippedAllMatch} = plan(db, query)
  return {cards: items.slice(0, DETACH_PREVIEW_LIMIT), limit: DETACH_PREVIEW_LIMIT, totalCards: items.length,
    totalCopies: items.reduce((sum, item) => sum + item.detach.length, 0), skippedAllMatch}
}

/**
 * Detaches every matching copy through the single-card routine, so preferences, location rows and the card's own path
 * are handled the same way as in the card editor. Files are never deleted. Each card is atomic; a failure is reported
 * and does not stop the others. `expectedCopies` guards against applying a plan other than the one the user reviewed.
 */
export function applyDetachCopies(db: ApiDb, query: DetachCopiesQuery & {expectedCopies: number}): DetachCopiesResult {
  const {items} = plan(db, query)
  const total = items.reduce((sum, item) => sum + item.detach.length, 0)
  if (total !== query.expectedCopies) throw sourceError('plan_changed', 409)
  const result: DetachCopiesResult = {cards: 0, copies: 0, failed: []}
  for (const item of items) {
    try {
      db.drizzle.transaction(() => { for (const copy of item.detach) detachMediaCopy(db, item.mediaId, copy.copyId) })
      result.cards += 1
      result.copies += item.detach.length
    } catch (err) {
      result.failed.push({mediaId: item.mediaId, code: (err as {code?: string}).code || 'copy_operation_failed'})
    }
  }
  return result
}
