import type {ApiDb} from '../types/db'
import {createSettingsRepository} from '../db/repositories/settings'
import {createTagsInMediaRepository} from '../db/repositories/tagsInMedia'
import {withChangeOperation} from '../db/changeHistory'
import {findSimilarByClip} from './mediaClipEmbeddings'
import {mediaSeriesKey} from './mediaSeriesDiversity'
import {canUseProFeature} from './proAccess'
import {invalidateMediaDerivedCaches} from './mediaCacheInvalidation'

export const AUTOMATIC_TAG_SOURCE = 'automatic:image-tags'
export const AUTOMATIC_TAG_SETTING = 'automaticImageTags'
const MIN_SIMILARITY = 0.9
const MIN_EXAMPLES = 3

type Config = {enabled: boolean; metaIds: number[]}
type Media = {id: number; path: string; name: string | null; basename: string | null; visualHash: string | null}
type Assignment = {mediaId: number; tagId: number; metaId: number}

export function parseAutomaticImageTags(value: unknown): Config {
  try {
    const parsed = JSON.parse(String(value ?? ''))
    const metaIds = Array.isArray(parsed?.metaIds)
      ? [...new Set<number>(parsed.metaIds.filter((id: unknown): id is number => typeof id === 'number' && Number.isSafeInteger(id) && id > 0))].sort((a, b) => a - b).slice(0, 32)
      : []
    return {enabled: parsed?.enabled === true, metaIds}
  } catch { return {enabled: false, metaIds: []} }
}

export function getAutomaticImageTagsConfig(db: ApiDb): Config {
  return parseAutomaticImageTags(createSettingsRepository(db.drizzle).findByOption(AUTOMATIC_TAG_SETTING)?.value)
}

function loadImage(db: ApiDb, id: number) {
  return db.sqlite.prepare(`SELECT m.id, m.path, m.name, m.basename, m.visualHash
    FROM media m JOIN mediaTypes mt ON mt.id = m.mediaTypeId
    WHERE m.id = ? AND mt.type = 'image' AND COALESCE(m.deletedAt, '') = ''`).get(id) as Media | undefined
}

function eligibleMetas(db: ApiDb, ids: number[]) {
  const meta = db.sqlite.prepare("SELECT id FROM meta WHERE id = ? AND type = 'array' AND COALESCE(categoryKind, 'generic') <> 'person'")
  return ids.filter(id => Boolean(meta.get(id)))
}

/** A revision of human examples, not a training loop fed by our own predictions. */
export function automaticImageTagsSignature(db: ApiDb, metaIds: number[]) {
  const history = db.sqlite.prepare(`SELECT COALESCE(MAX(id), 0) AS revision FROM changeHistory
    WHERE source <> ? AND (field LIKE 'tag:%' OR entityType = 'tag' OR field IN ('mediaTypeId', 'name'))`).get(AUTOMATIC_TAG_SOURCE) as {revision: number}
  const index = db.sqlite.prepare(`SELECT COALESCE(MAX(e.updatedAt), '') AS revision, COUNT(*) AS count
    FROM mediaClipEmbeddings e
    JOIN media m ON m.id = e.mediaId AND COALESCE(m.deletedAt, '') = ''
    JOIN tagsInMedia t ON t.mediaId = m.id
    JOIN tags ON tags.id = t.tagId AND tags.metaId = t.metaId AND COALESCE(tags.deletedAt, '') = ''
    WHERE NOT EXISTS (
      SELECT 1 FROM automaticTagAssignments a WHERE a.mediaId = t.mediaId AND a.tagId = t.tagId
    )`).get() as {revision: string; count: number}
  return JSON.stringify(['v1', metaIds, history.revision, index.revision, index.count])
}

/** A conservative nearest-neighbor classifier over the library's existing CLIP vectors.
 * Missing labels are not negative examples. Only labeled neighbors vote in each category.
 */
export async function applyAutomaticImageTags(db: ApiDb, mediaId: number, assertCurrent = () => {}) {
  const config = getAutomaticImageTagsConfig(db)
  if (!config.enabled || !canUseProFeature('ai_search')) return 0
  const metaIds = eligibleMetas(db, config.metaIds)
  const seed = loadImage(db, mediaId)
  if (!seed || !metaIds.length) return 0
  const signature = automaticImageTagsSignature(db, metaIds)
  const seedIndex = db.sqlite.prepare('SELECT updatedAt FROM mediaClipEmbeddings WHERE mediaId = ?').get(mediaId) as {updatedAt: string} | undefined
  const result = await findSimilarByClip(db, mediaId, {limit: 81, encodeSeedIfMissing: false})
  assertCurrent()
  if (!result.hasEmbedding) return 0
  // Settings or examples can change during the cooperative search. Never apply stale evidence.
  if (JSON.stringify(getAutomaticImageTagsConfig(db)) !== JSON.stringify(config)
    || !canUseProFeature('ai_search') || automaticImageTagsSignature(db, metaIds) !== signature) return 0
  const currentSeed = loadImage(db, mediaId)
  const currentIndex = db.sqlite.prepare('SELECT updatedAt FROM mediaClipEmbeddings WHERE mediaId = ?').get(mediaId) as {updatedAt: string} | undefined
  if (!currentSeed || currentSeed.path !== seed.path || currentIndex?.updatedAt !== seedIndex?.updatedAt) return 0

  const image = db.sqlite.prepare(`SELECT m.id, m.path, m.name, m.basename, m.visualHash
    FROM media m JOIN mediaTypes mt ON mt.id = m.mediaTypeId
    WHERE m.id = ? AND mt.type = 'image' AND COALESCE(m.deletedAt, '') = ''`)
  const assignments = db.sqlite.prepare(`SELECT t.mediaId, t.tagId, t.metaId FROM tagsInMedia t
    JOIN tags ON tags.id = t.tagId AND tags.metaId = t.metaId
    WHERE t.mediaId = ? AND COALESCE(tags.deletedAt, '') = '' AND NOT EXISTS (
      SELECT 1 FROM automaticTagAssignments a WHERE a.mediaId = t.mediaId AND a.tagId = t.tagId
    )`)
  const series = new Set([mediaSeriesKey(seed)].filter(Boolean))
  const hashes = new Set([seed.visualHash].filter(Boolean))
  const voters = new Map<number, Assignment[][]>()
  for (const hit of result.hits) {
    if (hit.id === mediaId || !Number.isFinite(hit.score) || hit.score < MIN_SIMILARITY) continue
    const row = image.get(hit.id) as Media | undefined
    if (!row) continue
    const key = mediaSeriesKey(row) || `id:${row.id}`
    if (series.has(key) || row.visualHash && hashes.has(row.visualHash)) continue
    const tags = assignments.all(row.id) as Assignment[]
    const relevant = tags.filter(tag => metaIds.includes(tag.metaId))
    if (!relevant.length) continue
    series.add(key)
    if (row.visualHash) hashes.add(row.visualHash)
    for (const metaId of metaIds) {
      const group = relevant.filter(tag => tag.metaId === metaId)
      if (!group.length) continue
      const category = voters.get(metaId) ?? []
      if (category.length < 12) category.push(group)
      voters.set(metaId, category)
    }
  }

  const predictions: Array<Assignment & {neighborIds: number[]}> = []
  for (const [metaId, groups] of voters) {
    if (groups.length < MIN_EXAMPLES) continue
    // Unanimity among independently labeled close matches; one dissent is enough to skip.
    for (const tag of groups[0]) {
      if (groups.every(group => group.some(other => other.tagId === tag.tagId))) {
        predictions.push({mediaId, metaId, tagId: tag.tagId, neighborIds: groups.map(group => group[0].mediaId)})
      }
    }
  }
  if (!predictions.length) return 0
  const exists = db.sqlite.prepare('SELECT 1 FROM tagsInMedia WHERE mediaId = ? AND tagId = ? AND metaId = ?')
  const recorded = db.sqlite.prepare('SELECT 1 FROM automaticTagAssignments WHERE mediaId = ? AND tagId = ?')
  const evidence = db.sqlite.prepare('INSERT INTO automaticTagAssignments(mediaId, tagId, metaId, neighborIds, createdAt) VALUES (?, ?, ?, ?, ?)')
  const repo = createTagsInMediaRepository(db.drizzle)
  const count = withChangeOperation(AUTOMATIC_TAG_SOURCE, () => db.sqlite.transaction(() => {
    let applied = 0
    for (const tag of predictions) {
      // Evidence survives removals and Undo: a rejected prediction is never forced back.
      if (exists.get(mediaId, tag.tagId, tag.metaId) || recorded.get(mediaId, tag.tagId)) continue
      const inserted = repo.bulkCreate([{mediaId, tagId: tag.tagId, metaId: tag.metaId}])
      if (!inserted.length) continue
      evidence.run(mediaId, tag.tagId, tag.metaId, JSON.stringify(tag.neighborIds), new Date().toISOString())
      applied += 1
    }
    return applied
  })())
  if (count) invalidateMediaDerivedCaches()
  return count
}
