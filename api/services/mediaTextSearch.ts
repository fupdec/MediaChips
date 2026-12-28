import type {ApiDb} from '../types/db'
import {queryAll} from '../db/utils/rawQuery'
import {transliterateToLatin} from '../../shared/transliterate'
import {containsLikePattern, likeSubjectSql} from './globalSearchMerge'
import {matchTagsByName, type NamedTag} from './tagNameMatch'

/** Cards and tags in Trash are not part of the library. */
const notDeleted = (table: string) => `(${table}.deletedAt IS NULL OR ${table}.deletedAt = '')`

/** Every word must occur in the name, the path or an assigned tag (its name or synonyms). */
function findByWords(db: ApiDb, text: string): number[] {
  const words = text.split(/\s+/).filter(Boolean)
  if (!words.length) return []
  const params: Record<string, unknown> = {}
  const where = words.map((word, index) => {
    params[`word${index}`] = containsLikePattern(word)
    return `(${likeSubjectSql('media.name', word)} LIKE :word${index} ESCAPE '\\'
      OR ${likeSubjectSql('media.path', word)} LIKE :word${index} ESCAPE '\\'
      OR media.id IN (SELECT link.mediaId FROM tagsInMedia link JOIN tags ON tags.id = link.tagId
        WHERE ${notDeleted('tags')} AND (${likeSubjectSql('tags.name', word)} LIKE :word${index} ESCAPE '\\'
          OR ${likeSubjectSql('tags.synonyms', word)} LIKE :word${index} ESCAPE '\\')))`
  })
  return queryAll<{id: number}>(db, `
    SELECT media.id FROM media WHERE ${notDeleted('media')} AND ${where.join(' AND ')} ORDER BY media.id
  `, params).map((row) => row.id)
}

/**
 * Cards by free text. A name may also be written by ear, in another alphabet or with a typo;
 * `similar` is then the name that was used instead.
 */
export function findMediaByText(db: ApiDb, text: string): {ids: number[]; similar?: string} {
  const query = text.trim()
  if (!query) return {ids: []}
  const ids = findByWords(db, query)
  if (ids.length) return {ids}
  const [tag] = matchTagsByName(queryAll<NamedTag>(db, `
    SELECT tags.id, tags.name, tags.synonyms FROM tags JOIN meta ON meta.id = tags.metaId AND meta.type = 'array'
    WHERE ${notDeleted('tags')}
  `), query, 1)
  if (tag) {
    const tagged = queryAll<{id: number}>(db, `
      SELECT media.id FROM media JOIN tagsInMedia link ON link.mediaId = media.id AND link.tagId = :tagId
      WHERE ${notDeleted('media')} ORDER BY media.id
    `, {tagId: tag.id}).map((row) => row.id)
    if (tagged.length) return {ids: tagged, similar: tag.name}
  }
  const latin = transliterateToLatin(query)
  const translated = latin === query ? [] : findByWords(db, latin)
  return translated.length ? {ids: translated, similar: latin} : {ids: []}
}
