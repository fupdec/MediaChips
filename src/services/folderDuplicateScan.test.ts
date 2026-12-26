import {beforeEach, expect, it, vi} from 'vitest'

const stream = vi.hoisted(() => vi.fn())
vi.mock('@/services/typedApi', () => ({typedApi: {streamScanFolderDuplicates: stream}}))
import {scanFolderDuplicatesByType, type FolderDuplicateEntry} from './folderDuplicateScan'

type Emit = (event: Record<string, unknown>) => void
const hit = {path: '/new/a.jpg', libraryPath: '/lib/a.jpg', libraryId: 7, parameter: 'oshash'}
const scan = async (mediaTypeIds: number[], signal = new AbortController().signal) => {
  const found: FolderDuplicateEntry[] = []
  const percents: number[] = []
  await scanFolderDuplicatesByType({
    folders: ['/new'], excluded: [], mediaTypeIds, signal,
    onProgress: ({percent}) => percents.push(percent), onDuplicates: entries => found.push(...entries),
  })
  return {found, percents}
}
beforeEach(() => { stream.mockReset() })

it('scans every media type and lists a file shared by two types once', async () => {
  stream.mockImplementation(async (body: {mediaTypeId: number}, _options: unknown, emit: Emit) => {
    emit({type: 'progress', processed: 1, total: 2})
    emit({type: 'complete', inLibrary: body.mediaTypeId === 1 ? [] : [hit], withinFolder: body.mediaTypeId === 1 ? [{paths: ['/new/x', '/new/y']}] : []})
  })
  const {found, percents} = await scan([1, 2, 3])
  expect(stream.mock.calls.map(([body]) => body.mediaTypeId)).toEqual([1, 2, 3])
  expect(found.map(entry => [entry.path, entry.duplicate.path, entry.duplicate.id]))
    .toEqual([['/new/y', '/new/x', undefined], ['/new/a.jpg', '/lib/a.jpg', 7]])
  expect(percents.map(Math.round)).toEqual([17, 50, 83])
})

it('does not start the next type after a stop and reports a server error', async () => {
  const controller = new AbortController()
  stream.mockImplementationOnce(async () => { controller.abort() })
  await scan([1, 2], controller.signal)
  expect(stream).toHaveBeenCalledTimes(1)
  stream.mockImplementationOnce(async (_body: unknown, _options: unknown, emit: Emit) => { emit({type: 'error', message: 'no access'}) })
  await expect(scan([1])).rejects.toThrow('no access')
})
