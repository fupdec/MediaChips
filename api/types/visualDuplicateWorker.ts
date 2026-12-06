import type {VisualDuplicateCluster, VisualHashRow, VisualSimilarityOptions} from '../services/visualHashSimilarity'

export type VisualDuplicateWorkerRequest = {rows: VisualHashRow[]; options: VisualSimilarityOptions}
export type VisualDuplicateWorkerResponse =
  | {ok: true; clusters: VisualDuplicateCluster[]}
  | {ok: false; error: string}
