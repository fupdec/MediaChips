/** Heuristic library profile suggestion from paths, type mix, and import source. No frame NSFW model. */

export const LIBRARY_PROFILE_IDS = ['adult', 'movies', 'photos'] as const
export type LibraryProfileId = (typeof LIBRARY_PROFILE_IDS)[number]

export type LibraryProfileSourceHint =
  | 'folder'
  | 'stash'
  | 'jellyfin'
  | 'plex'
  | 'emby'
  | 'cloud'
  | 'nas'

export type LibraryProfileTypeMix = {
  video: number
  image: number
  audio: number
  text: number
}

export type LibraryProfileSignalInput = {
  paths: string[]
  typeMix: LibraryProfileTypeMix
  sourceHint?: LibraryProfileSourceHint
  adultUiAvailable: boolean
}

export type LibraryProfileScore = {
  scores: Record<LibraryProfileId, number>
  /** Best profile when max ≥ threshold; otherwise null (chooser with no forced winner). */
  suggested: LibraryProfileId | null
  /** Stable machine keys for i18n (`library_profile_suggest.reasons.*`). */
  reasons: string[]
}

/** Minimum top score to auto-highlight a profile in the dialog. */
export const PROFILE_SUGGEST_THRESHOLD = 0.45

/**
 * Small curated path tokens (case-insensitive). Keep maintainable — site brands and
 * Stash-ish folder names only, not an exhaustive adult vocabulary.
 */
export const ADULT_PATH_TOKENS = [
  'stash',
  'performer',
  'performers',
  'tpdb',
  'theporndb',
  'jav',
  'censored',
  'uncensored',
  'onlyfans',
  'fansly',
  'manyvids',
  'pornhub',
  'xvideos',
  'xhamster',
  'spankbang',
  'brazzers',
  'realitykings',
  'naughtyamerica',
  'vixen',
  'blacked',
  'bangbros',
  'adult',
  'xxx',
  'nsfw',
] as const

const MOVIE_PATH_TOKENS = [
  'movies',
  'films',
  'cinema',
  'feature',
  'features',
  'bluray',
  'blu-ray',
  'dvdrip',
  'webrip',
  'web-dl',
  'remux',
  '1080p',
  '2160p',
  '4k',
  'imdb',
] as const

const PHOTO_PATH_TOKENS = [
  'photos',
  'photo',
  'pictures',
  'pics',
  'images',
  'camera',
  'dcim',
  'raw',
  'lightroom',
  'album',
  'albums',
  'vacation',
  'wedding',
] as const

const YEAR_FOLDER_RE = /(?:^|[\\/._\-\s])((?:19|20)\d{2})(?:$|[\\/._\-\s])/

function clamp01(n: number): number {
  if (!Number.isFinite(n)) return 0
  if (n <= 0) return 0
  if (n >= 1) return 1
  return n
}

function mixTotal(mix: LibraryProfileTypeMix): number {
  return Math.max(0, mix.video) + Math.max(0, mix.image) + Math.max(0, mix.audio) + Math.max(0, mix.text)
}

function countTokenHits(haystack: string, tokens: readonly string[]): number {
  let hits = 0
  for (const token of tokens) {
    if (haystack.includes(token)) hits += 1
  }
  return hits
}

function normalizePathBlob(paths: string[]): string {
  return paths
    .filter((p) => typeof p === 'string' && p.length > 0)
    .slice(0, 200)
    .join('\n')
    .toLowerCase()
    .replace(/\\/g, '/')
}

function yearLayoutHits(paths: string[]): number {
  let hits = 0
  for (const raw of paths.slice(0, 200)) {
    if (typeof raw !== 'string' || !raw) continue
    const normalized = raw.replace(/\\/g, '/')
    if (YEAR_FOLDER_RE.test(normalized)) hits += 1
  }
  return hits
}

function pushReason(reasons: string[], key: string) {
  if (!reasons.includes(key)) reasons.push(key)
}

/**
 * Score adult / movies / photos from plain signals.
 * Weights are documented in unit tests; scores are clamped to 0..1.
 */
export function scoreLibraryProfile(input: LibraryProfileSignalInput): LibraryProfileScore {
  const scores: Record<LibraryProfileId, number> = {adult: 0, movies: 0, photos: 0}
  const reasons: string[] = []

  const blob = normalizePathBlob(input.paths)
  const total = mixTotal(input.typeMix)
  const videoShare = total > 0 ? input.typeMix.video / total : 0
  const imageShare = total > 0 ? input.typeMix.image / total : 0

  const adultHits = blob ? countTokenHits(blob, ADULT_PATH_TOKENS) : 0
  const movieHits = blob ? countTokenHits(blob, MOVIE_PATH_TOKENS) : 0
  const photoHits = blob ? countTokenHits(blob, PHOTO_PATH_TOKENS) : 0
  const yearHits = yearLayoutHits(input.paths)
  const pathSample = Math.max(1, Math.min(input.paths.length, 200))

  if (input.sourceHint === 'stash') {
    scores.adult += 0.55
    pushReason(reasons, 'source_stash')
  } else if (
    input.sourceHint === 'jellyfin'
    || input.sourceHint === 'plex'
    || input.sourceHint === 'emby'
  ) {
    scores.movies += 0.4
    scores.adult -= 0.15
    pushReason(reasons, 'source_media_server')
  }

  if (adultHits > 0) {
    scores.adult += clamp01(0.18 + adultHits * 0.08)
    pushReason(reasons, 'path_adult_tokens')
  }
  if (movieHits > 0) {
    scores.movies += clamp01(0.12 + movieHits * 0.06)
    pushReason(reasons, 'path_movie_tokens')
  }
  if (photoHits > 0) {
    scores.photos += clamp01(0.12 + photoHits * 0.06)
    pushReason(reasons, 'path_photo_tokens')
  }

  if (yearHits / pathSample >= 0.25) {
    scores.movies += 0.22
    pushReason(reasons, 'year_folder_layout')
  }

  if (imageShare >= 0.7) {
    scores.photos += 0.45
    scores.movies -= 0.1
    scores.adult -= 0.05
    pushReason(reasons, 'image_heavy')
  } else if (videoShare >= 0.7) {
    scores.movies += 0.22
    scores.adult += 0.12
    scores.photos -= 0.15
    pushReason(reasons, 'video_heavy')
  }

  // Soft competition: path adult tokens beat generic video→movies when both fire.
  if (adultHits >= 2 && videoShare >= 0.5) {
    scores.adult += 0.1
    scores.movies -= 0.08
  }

  for (const id of LIBRARY_PROFILE_IDS) {
    scores[id] = clamp01(scores[id])
  }

  // Adult score still computed for reasons / messaging; Apply list is UI-gated.
  void input.adultUiAvailable

  return {
    scores,
    suggested: pickSuggestedProfile(scores),
    reasons,
  }
}

export function pickSuggestedProfile(
  scores: Record<LibraryProfileId, number>,
  threshold = PROFILE_SUGGEST_THRESHOLD,
): LibraryProfileId | null {
  let best: LibraryProfileId | null = null
  let bestScore = -1
  for (const id of LIBRARY_PROFILE_IDS) {
    const score = scores[id] ?? 0
    if (score > bestScore) {
      bestScore = score
      best = id
    }
  }
  if (best == null || bestScore < threshold) return null
  return best
}

/** Young-library gate used by API / UI before offering the dialog. */
export const LIBRARY_PROFILE_YOUNG_MEDIA_LIMIT = 50
