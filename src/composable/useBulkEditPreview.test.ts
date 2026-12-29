import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import {effectScope, nextTick, ref, type EffectScope} from 'vue'
import type {LibraryActionStep} from '@shared/libraryActions'
import {useBulkEditPreview} from './useBulkEditPreview'

const request = vi.hoisted(() => vi.fn())
vi.mock('@/services/typedApi/libraryActions', () => ({libraryActionsApi: {preview: request}}))

let scope: EffectScope
const shift = (delta: number): LibraryActionStep => ({kind: 'rating_shift', delta})
const setup = (steps: LibraryActionStep[]) => {
  const source = ref(steps)
  scope = effectScope()
  return {source, ...scope.run(() => useBulkEditPreview(source, () => [1, 2]))!}
}

beforeEach(() => { vi.useFakeTimers(); request.mockReset() })
afterEach(() => { scope.stop(); vi.useRealTimers() })

it('asks the server only when there is something to change', async () => {
  const {checking, source} = setup([])
  await vi.advanceTimersByTimeAsync(500)
  expect(request).not.toHaveBeenCalled()
  expect(checking.value).toBe(false)
  request.mockResolvedValue({id: 'a'})
  source.value = [shift(1)]
  await vi.advanceTimersByTimeAsync(500)
  expect(request).toHaveBeenCalledWith({scope: {ids: [1, 2]}, steps: [shift(1)]}, expect.any(AbortSignal))
})

it('drops the prepared change at once when the draft changes and ignores a late answer', async () => {
  let answer: (value: unknown) => void = () => {}
  request.mockResolvedValueOnce({id: 'first'})
    .mockImplementationOnce(() => new Promise((resolve) => { answer = resolve }))
    .mockResolvedValueOnce({id: 'third'})
  const {preview, source} = setup([shift(1)])
  await vi.advanceTimersByTimeAsync(500)
  expect(preview.value).toEqual({id: 'first'})
  source.value = [shift(-1)]
  await nextTick()
  expect(preview.value).toBeNull()
  await vi.advanceTimersByTimeAsync(500)
  source.value = [shift(0.5)]
  await vi.advanceTimersByTimeAsync(500)
  answer({id: 'second'})
  await vi.advanceTimersByTimeAsync(0)
  expect(preview.value).toEqual({id: 'third'})
})

it('shows why the change cannot be prepared', async () => {
  request.mockRejectedValue(new Error('The destination folder does not exist.'))
  const {error, checking} = setup([shift(1)])
  await vi.advanceTimersByTimeAsync(500)
  expect(error.value).toBe('The destination folder does not exist.')
  expect(checking.value).toBe(false)
})
