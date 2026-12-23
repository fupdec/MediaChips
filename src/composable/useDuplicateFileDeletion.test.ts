import {beforeEach, expect, it, vi} from 'vitest'
import {useDuplicateFileDeletion} from './useDuplicateFileDeletion'

const {deleteDuplicateFile, notifications} = vi.hoisted(() => ({
  deleteDuplicateFile: vi.fn(),
  notifications: {setNotification: vi.fn(), updateNotification: vi.fn(), closeNotification: vi.fn()},
}))
vi.mock('@/services/typedApi', () => ({typedApi: {deleteDuplicateFile}}))
vi.mock('@/stores/notifications', () => ({useNotificationsStore: () => notifications}))
vi.mock('vue-i18n', () => ({useI18n: () => ({
  t: (key: string, params: object = {}) => [key.replace('media.adding.', ''), ...Object.values(params)].join(' '),
})}))

const plan = ['/a', '/b', '/c'].map((path) => ({path, keepPath: '/kept'}))
beforeEach(() => {
  vi.resetAllMocks()
  vi.spyOn(console, 'error').mockImplementation(() => {})
})

it('goes on after a refusal and says what was kept and why', async () => {
  deleteDuplicateFile.mockResolvedValueOnce({})
    .mockRejectedValueOnce({response: {data: {code: 'different'}}})
    .mockRejectedValueOnce(new Error('offline'))
  expect(await useDuplicateFileDeletion().deleteDuplicates(plan)).toEqual([plan[0]])
  expect(notifications.setNotification).toHaveBeenLastCalledWith(expect.objectContaining({
    type: 'warning', title: 'duplicates_deleted 1 3', text: 'duplicate_kept.different 1 · duplicate_kept.error 1',
  }))
})

it('stops after the current file', async () => {
  const {deleteDuplicates, deletingDuplicates} = useDuplicateFileDeletion()
  deleteDuplicateFile.mockImplementationOnce(async () => {
    expect(deletingDuplicates.value).toBe(true)
    notifications.setNotification.mock.calls[0][0].actions[0].action()
  })
  expect(await deleteDuplicates(plan)).toEqual([plan[0]])
  expect(deleteDuplicateFile).toHaveBeenCalledOnce()
  expect(deletingDuplicates.value).toBe(false)
  expect(notifications.setNotification).toHaveBeenLastCalledWith(expect.objectContaining({text: 'duplicates_delete_stopped'}))
})
