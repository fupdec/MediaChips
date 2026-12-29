import {createPinia, setActivePinia} from 'pinia'
import {beforeEach, expect, it, vi} from 'vitest'
import type {MediaType} from '@/types/media'

const api = vi.hoisted(() => ({getFileList: vi.fn(), addMediaBulk: vi.fn()}))
vi.mock('@/services/typedApi', () => ({typedApi: api}))
vi.mock('@/i18n/loadLocale', () => ({i18n: {global: {t: (key: string) => key}}}))
vi.mock('@/services/notificationService', () => ({setNotification: vi.fn()}))
vi.mock('@/services/desktopChrome', () => ({scheduleDesktopChromeSync: vi.fn()}))
vi.mock('@/services/ensureStarterMeta', () => ({ensureStarterMeta: vi.fn()}))
vi.mock('@/services/libraryProfileSuggest', () => ({maybeOfferLibraryProfileSuggest: vi.fn()}))
vi.mock('@/composable/itemsListSync', () => ({useItemsListSync: vi.fn()}))
vi.mock('@/composable/useChooseLibraryFolder', () => ({
  registerFolderAsWatchedAfterImport: vi.fn(), unhideMediaTypesThatReceivedFiles: vi.fn(),
}))
vi.mock('@/composable/useFreeLibraryGate', () => ({
  useFreeLibraryGate: () => ({ensureCanImportMedia: async () => true, refreshLibraryCount: vi.fn()}),
}))

import {useAppStore} from '@/stores/app'
import {useTasksStore} from '@/stores/tasks'
import {useMediaAdding} from './AddingMedia'

const images = Array.from({length: 1200}, (_, index) => `/lib/${index}.jpg`)

function setup() {
  useAppStore().mediaTypes = [
    {id: 1, name: 'Videos', type: 'video', extensions: 'mp4', custom: false, order: 1},
    {id: 2, name: 'Images', type: 'image', extensions: 'jpg', custom: false, order: 2},
    {id: 6, name: 'Crash', type: 'file', extensions: 'dmg', custom: true, order: 6},
  ] as MediaType[]
  const tasks = useTasksStore()
  vi.spyOn(tasks, 'acquireHeavyTask').mockResolvedValue('token' as never)
  vi.spyOn(tasks, 'releaseHeavyTask').mockImplementation(() => undefined as never)
  vi.spyOn(tasks, 'setTask').mockResolvedValue('task' as never)
  vi.spyOn(tasks, 'updateTask').mockResolvedValue(undefined as never)
  vi.spyOn(tasks, 'removeTask').mockResolvedValue(undefined as never)
  Object.assign(tasks.mediaAdding, {paths: '/lib', excluded: '', is_fast_import: true, media_type_ids: []})
  return tasks.mediaAdding
}

beforeEach(() => {
  setActivePinia(createPinia())
  vi.clearAllMocks()
  api.addMediaBulk.mockImplementation(async ({files}: {files: string[]}) => (
    {data: {scanned: files.length, inserted: files.length, skipped: 0, errors: [], added: []}}
  ))
})

it('fast import lists a folder once for all media types and reports progress in files', async () => {
  api.getFileList.mockResolvedValue({data: {files: ['/lib/a.mp4', ...images, '/lib/app.dmg'], skippedZips: []}})
  const task = setup()
  const progress: number[][] = []
  const insert = api.addMediaBulk.getMockImplementation()!
  api.addMediaBulk.mockImplementation(async (body) => {
    progress.push([task.current, task.total])
    return insert(body)
  })

  await useMediaAdding().addMedia()

  expect(api.getFileList).toHaveBeenCalledTimes(1)
  expect(api.addMediaBulk.mock.calls.map(([body]) => [body.type.id, body.files.length]))
    .toEqual([[1, 1], [2, 500], [2, 500], [2, 200], [6, 1]])
  expect(api.addMediaBulk.mock.calls.every(([body]) => !body.roots && body.scannedRoots[0] === '/lib')).toBe(true)
  expect(progress).toEqual([[0, 1202], [1, 1202], [501, 1202], [1001, 1202], [1201, 1202]])
  expect(task).toMatchObject({finished: true, active: false, addedTotal: 1202})
})

it('Stop aborts a running folder scan and imports nothing', async () => {
  api.getFileList.mockImplementation((_body, signal: AbortSignal) => new Promise((_, reject) => {
    signal.addEventListener('abort', () => reject(new Error('canceled')))
  }))
  const task = setup()
  const run = useMediaAdding().addMedia()
  await vi.waitFor(() => expect(api.getFileList).toHaveBeenCalled())
  task.stopped = true
  await run

  expect(api.addMediaBulk).not.toHaveBeenCalled()
  expect(task).toMatchObject({finished: true, active: false, errors: [], status: 'media.adding.stopped'})
})

it('Stop ends the import after the current batch', async () => {
  api.getFileList.mockResolvedValue({data: {files: images, skippedZips: []}})
  const task = setup()
  api.addMediaBulk.mockImplementation(async () => {
    task.stopped = true
    return {data: {scanned: 500, inserted: 500, skipped: 0, errors: [], added: []}}
  })
  await useMediaAdding().addMedia()

  expect(api.addMediaBulk).toHaveBeenCalledTimes(1)
  expect(task).toMatchObject({finished: true, addedTotal: 500})
})
