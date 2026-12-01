import type {SceneIdentificationStats} from '../../../../shared/sceneIdentification'

export interface CoverageSegment {
  key: 'matched' | 'notFound' | 'unchecked'
  count: number
  /** Share of all videos, 0..100. */
  percent: number
}

/** Language-neutral labels of the confidence buckets (see SCENE_CONFIDENCE_BUCKET_EDGES). */
export const CONFIDENCE_BUCKET_LABELS = ['<50%', '50–70%', '70–85%', '85–95%', '≥95%'] as const

export function buildCoverageSegments(stats: SceneIdentificationStats): CoverageSegment[] {
  const total = Math.max(stats.totalMedia, stats.matched + stats.notFound)
  const unchecked = Math.max(total - stats.matched - stats.notFound, 0)
  const share = (count: number) => (total > 0 ? (count / total) * 100 : 0)

  return [
    {key: 'matched', count: stats.matched, percent: share(stats.matched)},
    {key: 'notFound', count: stats.notFound, percent: share(stats.notFound)},
    {key: 'unchecked', count: unchecked, percent: share(unchecked)},
  ]
}

export interface ConfidenceBar {
  label: string
  search: number
  review: number
  total: number
  /** Height relative to the tallest bar, 0..100. */
  height: number
}

export function buildConfidenceBars(stats: SceneIdentificationStats): ConfidenceBar[] {
  const bars = CONFIDENCE_BUCKET_LABELS.map((label, index) => {
    const search = stats.confidence.search[index] ?? 0
    const review = stats.confidence.review[index] ?? 0
    return {label, search, review, total: search + review, height: 0}
  })
  const max = Math.max(...bars.map((bar) => bar.total), 0)
  return bars.map((bar) => ({...bar, height: max > 0 ? Math.max((bar.total / max) * 100, bar.total > 0 ? 4 : 0) : 0}))
}

export function hasAnyLookups(stats: SceneIdentificationStats): boolean {
  return stats.matched + stats.notFound > 0
}
