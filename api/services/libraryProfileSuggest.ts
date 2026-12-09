import type {ApiDb} from '../types/db'
import {
  LIBRARY_PROFILE_IDS,
  LIBRARY_PROFILE_YOUNG_MEDIA_LIMIT,
  scoreLibraryProfile,
  type LibraryProfileId,
  type LibraryProfileScore,
  type LibraryProfileSourceHint,
  type LibraryProfileTypeMix,
} from '../../shared/libraryProfileScore'

const SAMPLE_PATH_LIMIT = 200

export const PROFILE_RECIPE_IDS: Record<LibraryProfileId, string> = {
  adult: 'adult-basic',
  movies: 'movies-basic',
  photos: 'photos-basic',
}

export const PROFILE_RECIPE_PATHS: Record<LibraryProfileId, string> = {
  adult: 'recipes/adult-basic.chiprecipe.json',
  movies: 'recipes/movies-basic.chiprecipe.json',
  photos: 'recipes/photos-basic.chiprecipe.json',
}

export const LIBRARY_PROFILE_SUGGESTION_OPTION = 'libraryProfileSuggestion'

const SOURCE_HINTS = new Set<LibraryProfileSourceHint>([
  'folder',
  'stash',
  'jellyfin',
  'plex',
  'emby',
  'cloud',
  'nas',
])

export type LibraryProfileRecipeRef = {
  id: string
  path: string
}

export type LibraryProfileSuggestResult = LibraryProfileScore & {
  sampleSize: number
  mediaTotal: number
  eligible: boolean
  suggestionState: string
  recipes: Record<LibraryProfileId, LibraryProfileRecipeRef>
}

export type LibraryProfileSuggestOptions = {
  sourceHint?: string | null
  adultUiAvailable?: boolean
  /** Files added in this import wave; used to detect a first fill from empty. */
  addedCount?: number | null
}

function emptyMix(): LibraryProfileTypeMix {
  return {video: 0, image: 0, audio: 0, text: 0}
}

function normalizeSourceHint(value: unknown): LibraryProfileSourceHint | undefined {
  if (typeof value !== 'string') return undefined
  const hint = value.trim().toLowerCase() as LibraryProfileSourceHint
  return SOURCE_HINTS.has(hint) ? hint : undefined
}

/** Sample up to N media paths (prefer media.path; fall back to location resourceKey). */
export function sampleLibraryPaths(db: ApiDb, limit = SAMPLE_PATH_LIMIT): string[] {
  const rows = db.sqlite.prepare(`
    SELECT COALESCE(NULLIF(m.path, ''), ml.resourceKey) AS samplePath
    FROM media m
    LEFT JOIN mediaLocations ml ON ml.mediaId = m.id
    WHERE COALESCE(m.deletedAt, '') = ''
    ORDER BY m.id DESC
    LIMIT ?
  `).all(limit) as Array<{samplePath: string | null}>

  const paths: string[] = []
  const seen = new Set<string>()
  for (const row of rows) {
    const value = typeof row.samplePath === 'string' ? row.samplePath.trim() : ''
    if (!value || seen.has(value)) continue
    seen.add(value)
    paths.push(value)
  }
  return paths
}

export function computeLibraryTypeMix(db: ApiDb): {mix: LibraryProfileTypeMix; mediaTotal: number} {
  const rows = db.sqlite.prepare(`
    SELECT lower(COALESCE(mt.type, '')) AS mediaType, COUNT(*) AS n
    FROM media m
    LEFT JOIN mediaTypes mt ON mt.id = m.mediaTypeId
    WHERE COALESCE(m.deletedAt, '') = ''
    GROUP BY lower(COALESCE(mt.type, ''))
  `).all() as Array<{mediaType: string; n: number}>

  const mix = emptyMix()
  let mediaTotal = 0
  for (const row of rows) {
    const n = Number(row.n) || 0
    mediaTotal += n
    if (row.mediaType === 'video') mix.video += n
    else if (row.mediaType === 'image') mix.image += n
    else if (row.mediaType === 'audio') mix.audio += n
    else if (row.mediaType === 'text') mix.text += n
  }
  return {mix, mediaTotal}
}

export function readLibraryProfileSuggestionState(db: ApiDb): string {
  const row = db.sqlite.prepare(
    `SELECT value FROM settings WHERE option = ? LIMIT 1`,
  ).get(LIBRARY_PROFILE_SUGGESTION_OPTION) as {value?: string | null} | undefined
  return row?.value == null ? '' : String(row.value)
}

function recipeMap(): Record<LibraryProfileId, LibraryProfileRecipeRef> {
  const out = {} as Record<LibraryProfileId, LibraryProfileRecipeRef>
  for (const id of LIBRARY_PROFILE_IDS) {
    out[id] = {id: PROFILE_RECIPE_IDS[id], path: PROFILE_RECIPE_PATHS[id]}
  }
  return out
}

export function suggestLibraryProfile(
  db: ApiDb,
  options: LibraryProfileSuggestOptions = {},
): LibraryProfileSuggestResult {
  const suggestionState = readLibraryProfileSuggestionState(db)
  const {mix, mediaTotal} = computeLibraryTypeMix(db)
  const paths = sampleLibraryPaths(db)
  const sourceHint = normalizeSourceHint(options.sourceHint)
  const adultUiAvailable = options.adultUiAvailable !== false

  const scored = scoreLibraryProfile({
    paths,
    typeMix: mix,
    sourceHint,
    adultUiAvailable,
  })

  const added = Math.max(0, Number(options.addedCount) || 0)
  const beforeCount = Math.max(0, mediaTotal - added)
  // First successful fill of an empty DB (any size), or still within the young-library cap.
  const firstFill = added > 0 && beforeCount === 0
  const young = mediaTotal > 0 && mediaTotal <= LIBRARY_PROFILE_YOUNG_MEDIA_LIMIT
  const eligible = suggestionState === '' && mediaTotal > 0 && (firstFill || young)

  return {
    ...scored,
    sampleSize: paths.length,
    mediaTotal,
    eligible,
    suggestionState,
    recipes: recipeMap(),
  }
}
