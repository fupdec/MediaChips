import {parentPort, workerData} from 'node:worker_threads'
import {ComicError} from '../services/comicPages'
import {indexUnpackedComic, unpackComicPages} from '../services/comicUnpack'
import type {ComicWorkerRequest, ComicWorkerResponse} from '../services/comicUnpackRunner'

if (!parentPort) throw new Error('comicArchiveWorker must run in a worker thread')

async function run(request: ComicWorkerRequest): Promise<ComicWorkerResponse> {
  try {
    return request.outDir === undefined
      ? {ok: true, index: await indexUnpackedComic(request.file)}
      : {ok: true, files: await unpackComicPages(request.file, request.outDir)}
  } catch (error) {
    return {
      ok: false,
      code: error instanceof ComicError ? error.code : 'comic_damaged',
      message: error instanceof Error ? error.message : String(error),
    }
  }
}

void run(workerData as ComicWorkerRequest).then((response) => parentPort!.postMessage(response))
