import type {OriginalJob, OriginalItem} from '@shared/originalOperations'
import type {MoveRequest} from './bulkMove'

export function tagMoveHistory(jobs: OriginalJob[]) {
  const attempts = new Map<string, OriginalItem>()
  for (const job of jobs) {
    for (const item of job.items) {
      if (item.undoMove && attempts.get(item.undoMove.itemId)?.state !== 'completed') {
        attempts.set(item.undoMove.itemId, item)
      }
    }
  }
  const groups = new Map<string, {
    id: string
    createdAt: string
    rows: {item: OriginalItem; attempt?: OriginalItem}[]
    requests: MoveRequest[]
  }>()
  for (const job of jobs) {
    for (const item of job.items) {
      if (!item.organize) continue
      const id = item.organize.group || job.id
      if (!groups.has(id)) groups.set(id, {id, createdAt: job.createdAt, rows: [], requests: []})
      const group = groups.get(id)!
      const attempt = attempts.get(item.id)
      group.rows.push({item, attempt})
      if (item.state !== 'completed' || !item.moveReceipt || !item.source || !item.mediaId) continue
      if (attempt && (attempt.state !== 'failed' || attempt.phase !== 'pending')) continue
      group.requests.push({id: item.mediaId, folder: '', restore: {
        ref: {jobId: job.id, itemId: item.id}, path: item.source.key,
      }})
    }
  }
  return [...groups.values()].reverse()
}
