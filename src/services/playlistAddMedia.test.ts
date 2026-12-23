import {beforeEach, describe, expect, it, vi} from 'vitest'
import {addMediaToPlaylist, notifyPlaylistAdd} from './playlistAddMedia'

const mocks = vi.hoisted(() => ({add: vi.fn(), notify: vi.fn()}))
vi.mock('@/services/typedApi', () => ({typedApi: {addManyToPlaylist: mocks.add}}))
vi.mock('@/services/notificationService', () => ({setNotification: mocks.notify}))
beforeEach(() => { vi.resetAllMocks() })

describe('addMediaToPlaylist', () => {
  it('sends unique ids in order, in parts, and keeps going after a failed part', async () => {
    const log = vi.spyOn(console, 'error').mockImplementation(() => {})
    const ids = Array.from({length: 5002}, (_, index) => index + 1)
    mocks.add.mockRejectedValueOnce(new Error('offline')).mockResolvedValueOnce({data: {added: 1, existing: 0, missingIds: [5002]}})
    const result = await addMediaToPlaylist(3, [...ids, 1, 2])
    expect(mocks.add.mock.calls.map(([body]) => body.mediaIds.length)).toEqual([5000, 2])
    expect(result.added).toBe(1)
    expect(result.failedIds).toEqual([...ids.slice(0, 5000), 5002])
    log.mockRestore()
  })

  it.each([
    [{added: 2, existing: 1, failedIds: []}, 'success'],
    [{added: 2, existing: 0, failedIds: [9]}, 'warning'],
    [{added: 0, existing: 0, failedIds: [9]}, 'error'],
  ])('reports %j as %s', (result, type) => {
    notifyPlaylistAdd(result, {title: 'T', name: 'List', t: key => key})
    expect(mocks.notify).toHaveBeenCalledWith(expect.objectContaining({type, context: ['List']}))
  })
})
