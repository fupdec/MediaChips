import {describe, expect, it, vi} from 'vitest'
import {runTrashChunks} from './trashChunks'

const range = (count: number) => Array.from({length: count}, (_, index) => index + 1)

describe('runTrashChunks', () => {
  it('continues after a failed chunk and names what was not confirmed', async () => {
    const media = vi.fn(async ({ids}: {ids: number[]}) => { if (ids.includes(3)) throw new Error('locked') })
    const tag = vi.fn(async () => undefined)
    const onProgress = vi.fn()
    const result = await runTrashChunks({media: range(5), tag: [8]}, {media, tag}, {size: 2, onProgress})
    expect(media.mock.calls.map(([body]) => body.ids)).toEqual([[1, 2], [3, 4], [5]])
    expect(result.failed).toEqual([{kind: 'media', id: 3}, {kind: 'media', id: 4}])
    expect(result.error).toMatchObject({message: 'locked'})
    expect(onProgress.mock.calls.map(([done]) => done)).toEqual([2, 4, 5, 6])
  })

  it('names items the server did not restore although it accepted the request', async () => {
    const tag = vi.fn(async ({ids}: {ids: number[]}) => ({data: {restoredIds: ids.filter(id => id !== 2)}}))
    const purge = vi.fn(async () => ({data: {}}))
    const result = await runTrashChunks({tag: range(3), media: [9]}, {tag, media: purge})
    expect(result.blocked).toEqual([{kind: 'tag', id: 2}])
    expect(result.failed).toEqual([])
  })

  it('stops before the next chunk', async () => {
    let stop = false
    const media = vi.fn(async () => { stop = true })
    const result = await runTrashChunks({media: range(4)}, {media}, {size: 2, shouldStop: () => stop})
    expect(result.stopped).toBe(true)
    expect(media).toHaveBeenCalledTimes(1)
  })
})
