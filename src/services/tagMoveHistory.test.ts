import {expect, it} from 'vitest'
import type {OriginalItem, OriginalJob} from '@shared/originalOperations'
import {tagMoveHistory} from './tagMoveHistory'

it('combines batches, excludes legacy and restored files and keeps conflicts retryable', () => {
  const item = (id: number): OriginalItem => ({
    id: String(id), mediaId: id, state: 'completed', phase: 'removed', kind: 'move', conflict: 'fail',
    bytes: 1, total: 1, organize: {root: '/to', source: '/from/' + id, group: 'run'},
    source: {key: '/from/' + id}, target: {key: '/to/tag/' + id}, moveReceipt: {file: 'file', from: 'from', to: 'to'},
  })
  const job = (id: string, items: OriginalItem[]): OriginalJob => ({id, items, state: 'completed', createdAt: '2026'})
  const history = tagMoveHistory([
    job('a', [item(1), {...item(2), moveReceipt: undefined}]),
    job('b', [item(3)]),
    job('undo', [
      {...item(4), organize: undefined, undoMove: {jobId: 'a', itemId: '1'}},
      {...item(5), organize: undefined, undoMove: {jobId: 'b', itemId: '3'}, state: 'failed', phase: 'pending'},
    ]),
  ])
  expect(history).toHaveLength(1)
  expect(history[0].rows).toHaveLength(3)
  expect(history[0].requests).toMatchObject([{id: 3, restore: {path: '/from/3', ref: {jobId: 'b', itemId: '3'}}}])
})
