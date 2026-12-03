import {parentPort, workerData} from 'worker_threads'
import {compactDatabaseFile} from '../services/libraryCompaction'

/** Runs one VACUUM off the server's main thread: rewriting a large library takes seconds. */

if (!parentPort) throw new Error('libraryCompactWorker must be started as a worker thread')
const port = parentPort
const {file} = workerData as {file: string}

try {
  port.postMessage({type: 'done', result: compactDatabaseFile(file)})
} catch (error) {
  port.postMessage({type: 'error', message: error instanceof Error ? error.message : String(error)})
}
