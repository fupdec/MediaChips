import {beforeEach, expect, it, vi} from 'vitest'
import {applySceneScrapedTagNames} from './sceneScraperApply'

const {createTags} = vi.hoisted(() => ({createTags: vi.fn()}))
vi.mock('@/services/typedApi', () => ({typedApi: {createTags}}))

beforeEach(() => createTags.mockReset())

it('forwards Trash conflict handling when creating scraped scene tags', async () => {
  createTags.mockResolvedValue({data: [{id: 42, name: 'Studio'}]})

  await expect(applySceneScrapedTagNames({
    metaId: 10,
    names: ['Studio'],
    currentTagIds: [],
    allTags: [],
  })).resolves.toEqual([42])

  expect(createTags).toHaveBeenCalledWith(
    [{name: 'Studio', metaId: 10}],
    {onTrashNameConflict: 'create'},
  )
})

it('forwards the restore option when the server still reports a name in Trash', async () => {
  createTags.mockRejectedValueOnce({response: {status: 409, data: {code: 'name_in_trash'}}})
    .mockResolvedValueOnce({data: [{id: 42, name: 'Studio'}]})

  await expect(applySceneScrapedTagNames({
    metaId: 10,
    names: ['Studio'],
    currentTagIds: [7],
    allTags: [],
  })).resolves.toEqual([7, 42])

  expect(createTags).toHaveBeenLastCalledWith(
    [{name: 'Studio', metaId: 10}],
    {onTrashNameConflict: 'restore'},
  )
})
