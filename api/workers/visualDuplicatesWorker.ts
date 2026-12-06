import {parentPort} from 'node:worker_threads'
import {clusterVisualMatches} from '../services/visualHashSimilarity'
import type {VisualDuplicateWorkerRequest, VisualDuplicateWorkerResponse} from '../types/visualDuplicateWorker'

if (!parentPort) throw new Error('visualDuplicatesWorker must run in a worker thread')

parentPort.on('message', (request: VisualDuplicateWorkerRequest) => {
  let response: VisualDuplicateWorkerResponse
  try {
    response = {ok: true, clusters: clusterVisualMatches(request.rows, request.options)}
  } catch (error) {
    response = {ok: false, error: error instanceof Error ? error.message : String(error)}
  }
  parentPort!.postMessage(response)
})
