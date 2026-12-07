import {parentPort} from 'node:worker_threads'
import Database from 'better-sqlite3'
import {rankByMaxCosineSimilarityHits, rankByMaxPairwiseCosineSimilarityHits, unpackFloat32Embeddings, type ClipEmbeddingCandidate} from '../services/clipEmbeddingMath'
import type {ClipSearchResult, ClipSearchWorkerRequest, ClipSearchWorkerResponse} from '../types/clipSearchWorker'

type Candidate = ClipEmbeddingCandidate & {mediaTypeId: number | null}
let library: string | undefined
let connection: Database.Database | undefined
const index = new Map<number, Candidate>()
const counts = new Map<number | null, number>()
const diagnostics = {fullLoads: 0, deltaLoads: 0, rowsRead: 0}
function remove(id: number) {
  const previous = index.get(id)
  if (previous) counts.set(previous.mediaTypeId, (counts.get(previous.mediaTypeId) ?? 0) - 1)
  index.delete(id)
}
function readRows(model: string, ids?: number[]) {
  if (ids) for (const id of ids) remove(id)
  const sql = `SELECT e.mediaId, e.embedding, e.dims, m.mediaTypeId
    FROM mediaClipEmbeddings e INNER JOIN media m ON m.id = e.mediaId
    WHERE e.model = ? ${ids ? `AND e.mediaId IN (${ids.map(() => '?').join(',')})` : ''}`
  for (const raw of connection!.prepare(sql).iterate(model, ...(ids ?? []))) {
    const row = raw as {mediaId: number; embedding: Buffer; dims: number; mediaTypeId: number | null}
    diagnostics.rowsRead += 1
    const embeddings = unpackFloat32Embeddings(row.embedding, Number(row.dims))
    if (!(Number(row.mediaId) > 0) || !embeddings.some(vector => vector.length > 0)) continue
    const candidate = {id: Number(row.mediaId), mediaTypeId: row.mediaTypeId == null ? null : Number(row.mediaTypeId), embeddings}
    index.set(candidate.id, candidate)
    counts.set(candidate.mediaTypeId, (counts.get(candidate.mediaTypeId) ?? 0) + 1)
  }
}
function search(request: ClipSearchWorkerRequest): ClipSearchResult {
  const switched = library !== request.library
  if (switched || request.full || request.changedIds.length) {
    connection = new Database(request.file, {readonly: true, fileMustExist: true})
    try {
      connection.pragma('query_only = ON')
      if (switched || request.full) {
        index.clear()
        counts.clear()
        readRows(request.model)
        diagnostics.fullLoads += 1
      } else {
        for (let offset = 0; offset < request.changedIds.length; offset += 500) readRows(request.model, request.changedIds.slice(offset, offset + 500))
        diagnostics.deltaLoads += 1
      }
      library = request.library
    } finally {
      // Keep vectors, not SQLite file handles: idle ranking must never block restore/rename on Windows.
      connection.close()
      connection = undefined
    }
  }
  const operation = request.operation
  if (operation.kind === 'stats') {
    return {hits: [], indexedCount: operation.mediaTypeId == null ? index.size : counts.get(operation.mediaTypeId) ?? 0, diagnostics: {...diagnostics}}
  }
  const candidates = [...index.values()].filter(row => (operation.mediaTypeId == null || row.mediaTypeId === operation.mediaTypeId)
    && (operation.kind !== 'pairwise' || row.id !== operation.excludeId))
  const hits = operation.kind === 'text'
    ? rankByMaxCosineSimilarityHits(operation.query, candidates, operation.limit).map(hit => ({...hit, tileCount: index.get(hit.id)!.embeddings.length}))
    : rankByMaxPairwiseCosineSimilarityHits(operation.seed, candidates, operation.limit)
  return {hits, indexedCount: candidates.length, diagnostics: {...diagnostics}}
}
if (!parentPort) throw new Error('clipSearchWorker must run in a worker thread')
parentPort.on('message', (request: ClipSearchWorkerRequest) => {
  let response: ClipSearchWorkerResponse
  try { response = {ok: true, result: search(request)} }
  catch (error) { response = {ok: false, error: error instanceof Error ? error.message : String(error)} }
  parentPort!.postMessage(response)
})
