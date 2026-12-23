/** @vitest-environment node */
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../db/testUtils/createTestDb'
import type {ApiDb} from '../types/db'
import {getBulkJob, resetBulkJobsForTests, waitForBulkJobForTests} from './bulkJobs'
import {startEntityDeleteJob} from './entityDeleteJob'
import {restoreTrashTags, softDeleteTag} from './entityTrash'

let fixture: TestDb, db: ApiDb, ids: number[]
beforeEach(() => {
  resetBulkJobsForTests()
  fixture = createTestDb('entity-delete-job')
  db = {...fixture, path: fixture.dbPath} as ApiDb
  const insert = fixture.sqlite.prepare("INSERT INTO tags (name, metaId, createdAt, updatedAt) VALUES (?, 1, '2026', '2026')")
  ids = Array.from({length: 600}, (_, i) => Number(insert.run(`tag ${i}`).lastInsertRowid))
})
afterEach(() => closeTestDb(fixture))
const active = () => (fixture.sqlite.prepare('SELECT COUNT(*) AS n FROM tags WHERE deletedAt IS NULL AND name LIKE ?').get('tag %') as {n: number}).n
async function finish(job: {id: string}) { await waitForBulkJobForTests(job.id); return getBulkJob(job.id)! }

describe('startEntityDeleteJob', () => {
  it('moves every tag to the trash in batches, and they can be restored', async () => {
    const afterBatch = vi.fn()
    const job = await finish(startEntityDeleteJob(db, {kind: 'tag', ids, permanent: false, softDelete: softDeleteTag, hardDelete: vi.fn(), afterBatch}))
    expect(job).toMatchObject({status: 'completed', doneCount: 600, failedCount: 0})
    expect(afterBatch).toHaveBeenCalledTimes(2)
    expect(active()).toBe(0)
    expect(restoreTrashTags(db, ids)).toHaveLength(600)
    expect(active()).toBe(600)
  })

  it('records single failures of a permanent delete and continues', async () => {
    const log = vi.spyOn(console, 'error').mockImplementation(() => {})
    const hardDelete = vi.fn((id: number) => { if (id === ids[3]) throw new Error('locked') })
    const job = await finish(startEntityDeleteJob(db, {kind: 'tag', ids: ids.slice(0, 60), permanent: true, softDelete: vi.fn(), hardDelete}))
    expect(hardDelete).toHaveBeenCalledTimes(60)
    expect(job).toMatchObject({status: 'completed', doneCount: 59, failedIds: [ids[3]]})
    log.mockRestore()
  })
})
