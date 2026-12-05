import type {ApiDb} from '../types/db'
import {queryAll, queryGet} from '../db/utils/rawQuery'
import {notInTrashSql} from '../../shared/entityTrash'
import {findSimilarByClip} from './mediaClipEmbeddings'
import {mediaSeriesKey} from './mediaSeriesDiversity'

// Conservative starting threshold, not a calibrated probability of a correct tag.
const MIN_SIMILARITY = 0.75

type Neighbor = {id: number; name: string; path: string; basename: string | null}
type TagRow = {mediaId: number; tagId: number; metaId: number; name: string}

/** Indexed previews only: opening an editor must never start model downloads or encoding. */
export async function suggestEditorTagsFromSimilar(db: ApiDb, seedId: number) {
  const empty = {suggestions: [], neighbors: []}
  if (!Number.isInteger(seedId) || seedId <= 0) return empty
  const seed = queryGet<Neighbor>(db, `SELECT id, name, path, basename FROM media
    WHERE id = :seedId AND ${notInTrashSql('media')}`, {seedId})
  if (!seed) return empty
  const similar = await findSimilarByClip(db, seedId, {limit: 49, encodeSeedIfMissing: false})
  const hits = similar.hits.filter(hit => hit.score >= MIN_SIMILARITY)
  if (!hits.length) return empty
  const ids = hits.map(hit => hit.id)
  const rows = queryAll<Neighbor>(db, `SELECT id, name, path, basename FROM media
    WHERE id IN (:ids) AND ${notInTrashSql('media')}`, {ids})
  const byId = new Map(rows.map(row => [row.id, row]))
  const series = new Set([mediaSeriesKey(seed)].filter(Boolean))
  const neighbors: Neighbor[] = []
  for (const hit of hits) {
    const row = byId.get(hit.id)
    if (!row) continue
    const key = mediaSeriesKey(row) || `id:${row.id}`
    if (series.has(key)) continue
    series.add(key)
    neighbors.push(row)
    if (neighbors.length === 16) break
  }
  if (neighbors.length < 2) return empty
  const tags = queryAll<TagRow>(db, `
    SELECT DISTINCT tim.mediaId, tim.tagId, tim.metaId, tags.name
    FROM tagsInMedia tim JOIN tags ON tags.id = tim.tagId
    WHERE tim.mediaId IN (:ids) AND ${notInTrashSql('tags')}
      AND tags.metaId = tim.metaId
      AND NOT EXISTS (SELECT 1 FROM tagsInMedia mine
        WHERE mine.mediaId = :seedId AND mine.tagId = tim.tagId AND mine.metaId = tim.metaId)
  `, {ids: neighbors.map(row => row.id), seedId})
  const groups = new Map<string, {tagId: number; metaId: number; name: string; count: number; neighborIds: number[]}>()
  for (const tag of tags) {
    const key = `${tag.metaId}:${tag.tagId}`
    const group = groups.get(key) ?? {tagId: tag.tagId, metaId: tag.metaId, name: tag.name, count: 0, neighborIds: []}
    group.neighborIds.push(tag.mediaId)
    group.count += 1
    groups.set(key, group)
  }
  const suggestions = [...groups.values()]
    .filter(tag => tag.count >= 2)
    .sort((a, b) => b.count - a.count || a.name.localeCompare(b.name))
    .slice(0, 40)
  const contributors = new Set(suggestions.flatMap(tag => tag.neighborIds))
  return {
    suggestions,
    neighbors: neighbors.filter(row => contributors.has(row.id))
      .map(row => ({id: row.id, name: row.name || row.basename || row.path.replace(/\\/g, '/').split('/').pop() || String(row.id)})),
  }
}
