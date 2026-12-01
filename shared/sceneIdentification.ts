/** Provider key stored with each recorded scene lookup (`sceneIdentifications.provider`). */
export const SCENE_PROVIDER_TPDB = 'tpdb'

/** Upper edges of the confidence histogram buckets: <0.5, 0.5-0.7, 0.7-0.85, 0.85-0.95, >=0.95. */
export const SCENE_CONFIDENCE_BUCKET_EDGES = [0.5, 0.7, 0.85, 0.95] as const

export interface SceneIdentificationStats {
  /** Videos of the media type (or all media when none is given). */
  totalMedia: number
  matched: number
  notFound: number
  /** Matched files by how they were found. */
  byMethod: Record<'oshash' | 'search' | 'review' | 'manual', number>
  /** Counts per confidence bucket for file-name and review matches. */
  confidence: {search: number[]; review: number[]}
  lastCheckedAt: string | null
}
