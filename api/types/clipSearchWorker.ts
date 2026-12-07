import type {ClipEmbeddingVector, ClipPairwiseSimilarityHit} from '../services/clipEmbeddingMath'

export type ClipSearchOperation = {mediaTypeId?: number | null} & (
  | {kind: 'stats'}
  | {kind: 'text'; query: ClipEmbeddingVector; limit: number}
  | {kind: 'pairwise'; seed: ClipEmbeddingVector[]; limit: number; excludeId?: number}
)
export type ClipSearchWorkerRequest = {
  library: string
  file: string
  model: string
  full: boolean
  changedIds: number[]
  operation: ClipSearchOperation
}
export type ClipSearchResult = {
  hits: ClipPairwiseSimilarityHit[]
  indexedCount: number
  diagnostics: {fullLoads: number; deltaLoads: number; rowsRead: number}
}
export type ClipSearchWorkerResponse = {ok: true; result: ClipSearchResult} | {ok: false; error: string}
