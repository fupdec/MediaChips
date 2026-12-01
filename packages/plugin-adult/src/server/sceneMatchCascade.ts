/**
 * Pure part of the scene matching cascade (the network calls stay in the controller):
 *   1. exact oshash hit            -> applied by the client as before ("oshash")
 *   2. filename-based text search  -> candidates ranked by confidence ("search")
 */
import {parseSceneFilename, type ParsedSceneFilename} from '../utils/sceneFilenameParse'
import {
  pickAutoApplyCandidate,
  rankSceneCandidates,
  type SceneMatchConfidence,
  type ScoredSceneInput,
} from '../utils/sceneMatchScoring'

export interface SceneMatchEntry {
  sceneId: string
  /** 0..1 */
  score: number
  confidence: SceneMatchConfidence
}

export interface RankedTextMatches<T> {
  /** Scenes, best first. */
  data: T[]
  /** Same order as `data`. */
  matches: SceneMatchEntry[]
  /** Set only when one candidate is safe to apply without review. */
  autoApplySceneId: string | null
}

export interface MediaForMatching {
  basename?: unknown
  name?: unknown
  path?: unknown
}

export function parseMediaFilename(media: MediaForMatching): ParsedSceneFilename {
  const fileName = String(
    media.basename || String(media.path || '').replace(/\\/g, '/').split('/').pop() || media.name || '',
  )
  return parseSceneFilename(fileName)
}

/** The search term to send to the provider; the client's own query is only a fallback. */
export function buildSceneSearchTerms(parsed: ParsedSceneFilename, clientQuery: string): string[] {
  const terms = [parsed.query, parsed.title, clientQuery.trim()]
    .map((term) => term.trim())
    .filter(Boolean)
  return [...new Set(terms)]
}

export function rankTextMatches<T extends ScoredSceneInput & {id: string}>({
  scenes,
  parsed,
  durationSec,
  limit,
}: {
  scenes: T[]
  parsed: ParsedSceneFilename
  durationSec?: number | null
  limit: number
}): RankedTextMatches<T> {
  const ranked = rankSceneCandidates({durationSec, parsed}, scenes)
  const top = ranked.slice(0, limit)
  const auto = pickAutoApplyCandidate(ranked)

  return {
    data: top.map((entry) => entry.scene),
    matches: top.map((entry) => ({
      sceneId: entry.scene.id,
      score: Math.round(entry.match.score * 1000) / 1000,
      confidence: entry.match.confidence,
    })),
    autoApplySceneId: auto ? auto.scene.id : null,
  }
}
