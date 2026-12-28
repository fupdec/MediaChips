import {beforeEach, expect, it, vi} from 'vitest'

const mocks = vi.hoisted(() => ({
  createBackup: vi.fn(),
  get: vi.fn(),
  release: vi.fn(),
}))
vi.mock('@/services/typedApi', () => ({typedApi: {createBackup: mocks.createBackup}}))
vi.mock('@/services/notificationService', () => ({setNotification: vi.fn()}))
vi.mock('@/services/heavyTaskBusy', () => ({heavyTaskBusyTexts: vi.fn()}))
vi.mock('@/stores/tasks', () => ({
  useTasksStore: () => ({
    acquireHeavyTask: async () => 'token',
    setTask: () => 1,
    removeTask: vi.fn(),
    releaseHeavyTask: mocks.release,
  }),
}))

import {runLibraryBackupTask} from './libraryBackupTask'

beforeEach(() => {
  vi.clearAllMocks()
  mocks.createBackup.mockResolvedValue(undefined)
})

it('creates full backups by default and database-only backups when requested', async () => {
  const options = {databaseId: 'library', name: 'Library', t: (key: string) => key}
  expect(await runLibraryBackupTask(options)).toBe(true)
  expect(mocks.createBackup).toHaveBeenLastCalledWith('library')
  expect(await runLibraryBackupTask({...options, databaseOnly: true})).toBe(true)
  expect(mocks.createBackup).toHaveBeenLastCalledWith('library', {databaseOnly: true})
  expect(mocks.release).toHaveBeenCalledTimes(2)
})
