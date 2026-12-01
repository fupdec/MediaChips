/**
 * Confidence scoring for text-search scene candidates. Pure and dependency-free so the
 * server cascade, the batch store and the review queue can share one definition.
 */
import type {ParsedSceneFilename} from './sceneFilenameParse'

export type SceneMatchConfidence = 'high' | 'medium' | 'low'

export interface ScoredSceneInput {
  title?: string | null
  date?: string | null
  release_date?: string | null
  /** Seconds. */
  duration?: number | null
  studio?: {name?: string | null} | null
}

export interface SceneMatchMedia {
  /** Seconds. */
  durationSec?: number | null
  parsed: ParsedSceneFilename
}

export interface SceneMatchScore {
  /** 0..1, weighted over the signals that were available. */
  score: number
  confidence: SceneMatchConfidence
  /** Which signals could be compared (>= 2 is required for "high"). */
  signals: Array<'title' | 'duration' | 'studio' | 'date'>
  /** Duration differs so much that this is probably another scene/cut. */
  durationMismatch: boolean
}

export const SCENE_MATCH_HIGH = 0.85
export const SCENE_MATCH_MEDIUM = 0.5

const WEIGHTS = {title: 0.4, duration: 0.3, studio: 0.15, date: 0.15} as const

export function normalizeMatchText(text: string): string {
  return String(text || '')
    .normalize('NFKD')
    .replace(/[̀-ͯ]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, ' ')
    .trim()
}

function tokens(text: string): Set<string> {
  return new Set(normalizeMatchText(text).split(' ').filter((t) => t.length > 1))
}

export function titleSimilarity(a: string, b: string): number {
  const ta = tokens(a)
  const tb = tokens(b)
  if (!ta.size || !tb.size) return 0
  let common = 0
  for (const t of ta) if (tb.has(t)) common++
  // Overlap against the smaller set: file names often carry extra words (performers, tags).
  return common / Math.min(ta.size, tb.size)
}

export function durationSimilarity(mediaSec: number, sceneSec: number): number {
  const diff = Math.abs(mediaSec - sceneSec) / Math.max(mediaSec, sceneSec)
  if (diff <= 0.02) return 1
  if (diff <= 0.05) return 0.6
  if (diff <= 0.1) return 0.2
  return 0
}

function studioSimilarity(parsed: string, scene: string): number {
  const a = normalizeMatchText(parsed).replace(/ /g, '')
  const b = normalizeMatchText(scene).replace(/ /g, '')
  if (!a || !b) return 0
  return a === b || a.includes(b) || b.includes(a) ? 1 : 0
}

export function scoreSceneMatch(media: SceneMatchMedia, scene: ScoredSceneInput): SceneMatchScore {
  const parts: Array<[keyof typeof WEIGHTS, number]> = []
  let durationMismatch = false

  const queryText = media.parsed.title || media.parsed.query
  if (queryText && scene.title) {
    parts.push(['title', titleSimilarity(queryText, scene.title)])
  }

  const mediaSec = Number(media.durationSec)
  const sceneSec = Number(scene.duration)
  if (mediaSec > 0 && sceneSec > 0) {
    const sim = durationSimilarity(mediaSec, sceneSec)
    parts.push(['duration', sim])
    durationMismatch = sim === 0
  }

  if (media.parsed.studio && scene.studio?.name) {
    parts.push(['studio', studioSimilarity(media.parsed.studio, scene.studio.name)])
  }

  const sceneDate = scene.release_date || scene.date
  if (media.parsed.date && sceneDate) {
    parts.push(['date', media.parsed.date === String(sceneDate).slice(0, 10) ? 1 : 0])
  }

  if (!parts.length) {
    return {score: 0, confidence: 'low', signals: [], durationMismatch}
  }

  const weightSum = parts.reduce((sum, [key]) => sum + WEIGHTS[key], 0)
  const score = parts.reduce((sum, [key, value]) => sum + WEIGHTS[key] * value, 0) / weightSum

  let confidence: SceneMatchConfidence = 'low'
  if (score >= SCENE_MATCH_HIGH && parts.length >= 2 && !durationMismatch) confidence = 'high'
  else if (score >= SCENE_MATCH_MEDIUM) confidence = 'medium'

  return {score, confidence, signals: parts.map(([key]) => key), durationMismatch}
}

export interface RankedSceneCandidate<T extends ScoredSceneInput> {
  scene: T
  match: SceneMatchScore
}

/** Best first. Ties keep the provider's order (it already ranks by relevance). */
export function rankSceneCandidates<T extends ScoredSceneInput>(
  media: SceneMatchMedia,
  scenes: T[],
): Array<RankedSceneCandidate<T>> {
  return scenes
    .map((scene, index) => ({scene, match: scoreSceneMatch(media, scene), index}))
    .sort((x, y) => y.match.score - x.match.score || x.index - y.index)
    .map(({scene, match}) => ({scene, match}))
}

/**
 * A text match may be applied without asking only when it is "high" and clearly ahead
 * of the runner-up, so two near-identical scenes still go to review.
 */
export function pickAutoApplyCandidate<T extends ScoredSceneInput>(
  ranked: Array<RankedSceneCandidate<T>>,
  minLead = 0.15,
): RankedSceneCandidate<T> | null {
  const [best, second] = ranked
  if (!best || best.match.confidence !== 'high') return null
  if (second && best.match.score - second.match.score < minLead) return null
  return best
}
