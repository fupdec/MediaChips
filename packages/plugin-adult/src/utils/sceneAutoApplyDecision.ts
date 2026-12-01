import type {SceneScraperScene, SceneScraperSearchResponse} from '../types/sceneScraper'

export type SceneMatchConfidenceLevel = 'high' | 'medium' | 'low'

export interface SceneReviewCandidate {
  scene: SceneScraperScene
  /** 0..1, or null when the provider gave an exact fingerprint hit without a score. */
  score: number | null
  confidence: SceneMatchConfidenceLevel
}

export type SceneAutoApplyDecision =
  | {kind: 'apply'; scene: SceneScraperScene}
  | {kind: 'review'; candidates: SceneReviewCandidate[]}
  | {kind: 'no_match'}

/**
 * Decides what a batch run does with a match response, without touching the network or the DB:
 *  - exactly one fingerprint hit            -> apply
 *  - several fingerprint hits               -> review
 *  - a confident text match (opt-in)        -> apply
 *  - text candidates that are not "low"     -> review
 *  - otherwise                              -> no match
 */
export function decideSceneAutoApply({
  response,
  requireExactOshash,
  autoApplyTextMatches,
}: {
  response: SceneScraperSearchResponse
  requireExactOshash: boolean
  autoApplyTextMatches: boolean
}): SceneAutoApplyDecision {
  const scenes = response.data || []
  if (!scenes.length) return {kind: 'no_match'}

  if (response.matchMethod === 'oshash') {
    if (scenes.length === 1) return {kind: 'apply', scene: scenes[0]}
    return {
      kind: 'review',
      candidates: scenes.map((scene) => ({scene, score: null, confidence: 'medium'})),
    }
  }

  // Legacy behaviour for callers that explicitly allow any first result.
  if (!requireExactOshash) return {kind: 'apply', scene: scenes[0]}

  const byId = new Map((response.matches || []).map((entry) => [entry.sceneId, entry]))

  if (autoApplyTextMatches && response.autoApplySceneId) {
    const scene = scenes.find((item) => item.id === response.autoApplySceneId)
    if (scene) return {kind: 'apply', scene}
  }

  const candidates = scenes
    .map((scene): SceneReviewCandidate => {
      const match = byId.get(scene.id)
      return {scene, score: match?.score ?? null, confidence: match?.confidence ?? 'low'}
    })
    .filter((candidate) => candidate.confidence !== 'low')

  return candidates.length ? {kind: 'review', candidates} : {kind: 'no_match'}
}

/**
 * Whether an automatic apply may replace the video cover with the scene poster. Covers carry no
 * "set by the user" marker, so the only reliable protection is this switch (on by default).
 */
export function shouldApplyAutoPoster(setting: string | null | undefined, applyPoster = true): boolean {
  return applyPoster && setting !== '0'
}
