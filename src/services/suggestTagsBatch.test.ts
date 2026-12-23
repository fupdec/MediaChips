import {beforeEach, describe, expect, it, vi} from 'vitest'
import {suggestTagsForMany} from './suggestTagsBatch'

const mocks = vi.hoisted(() => ({suggest: vi.fn(), setTask: vi.fn(), updateTask: vi.fn(), removeTask: vi.fn()}))
vi.mock('@/services/typedApi', () => ({typedApi: {suggestTagsFromSimilar: mocks.suggest}}))
vi.mock('@/stores/tasks', () => ({useTasksStore: () => mocks}))

const ids = Array.from({length: 250}, (_, index) => index + 1)
beforeEach(() => {
  vi.resetAllMocks()
  mocks.setTask.mockReturnValue('task')
  mocks.suggest.mockImplementation(async ({mediaIds}: {mediaIds: number[]}) => ({
    data: {items: mediaIds.map(mediaId => ({mediaId})), applied: mediaIds.length, suggested: 1},
  }))
})

describe('suggestTagsForMany', () => {
  it('stays within the request limit and sums the parts', async () => {
    const result = await suggestTagsForMany(ids, {apply: true})
    expect(mocks.suggest.mock.calls.map(([body]) => body.mediaIds.length)).toEqual([100, 100, 50])
    expect(result).toMatchObject({applied: 250, suggested: 3})
    expect(result.items).toHaveLength(250)
    expect(mocks.setTask).not.toHaveBeenCalled()
  })

  it('stops between parts and always removes the task', async () => {
    mocks.suggest.mockImplementationOnce(async () => {
      mocks.setTask.mock.calls[0][0].action()
      return {data: {items: [], applied: 5, suggested: 5}}
    })
    expect((await suggestTagsForMany(ids, {}, {title: 'T', icon: 'i'})).applied).toBe(5)
    expect(mocks.suggest).toHaveBeenCalledTimes(1)
    expect(mocks.removeTask).toHaveBeenCalledWith('task')
  })

  it('keeps the parts that went through and throws only when none did', async () => {
    const log = vi.spyOn(console, 'error').mockImplementation(() => {})
    mocks.suggest.mockRejectedValueOnce(new Error('busy'))
    expect((await suggestTagsForMany(ids, {})).applied).toBe(150)
    mocks.suggest.mockRejectedValue(new Error('offline'))
    await expect(suggestTagsForMany(ids, {})).rejects.toThrow('offline')
    log.mockRestore()
  })
})
