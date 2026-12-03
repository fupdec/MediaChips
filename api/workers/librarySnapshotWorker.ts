import {parentPort, workerData} from 'worker_threads'
import {writeLibrarySnapshot} from '../services/librarySnapshotWrite'

/** Runs one snapshot off the server's main thread: VACUUM and gzip of a large library take seconds. */

if (!parentPort) throw new Error('librarySnapshotWorker must be started as a worker thread')
const port = parentPort
const {dbPath, file} = workerData as {dbPath: string; file: string}

writeLibrarySnapshot(dbPath, file, () => port.postMessage({type: 'copied'}))
  .then(result => port.postMessage({type: 'done', result}))
  .catch((error: unknown) => port.postMessage({type: 'error', message: error instanceof Error ? error.message : String(error)}))
