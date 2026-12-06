// @vitest-environment node
import {expect, it} from 'vitest'
import {createTestDb, closeTestDb} from '../testUtils/createTestDb'
import {copyAutomaticTagEvidence} from './automaticTags'

it('retains provenance across media and tag merges, including removals and collisions', () => {
  const db = createTestDb('automatic-tag-evidence')
  try {
    db.sqlite.exec("INSERT INTO automaticTagAssignments VALUES(1,10,5,'[3,4,5]','now'),(2,10,5,'[6,7,8]','now')")
    db.drizzle.transaction(tx => {
      copyAutomaticTagEvidence(tx, 'mediaId', [1, 2], 3)
      copyAutomaticTagEvidence(tx, 'tagId', [10], 11)
    })
    const rows = db.sqlite.prepare('SELECT mediaId, tagId FROM automaticTagAssignments ORDER BY mediaId, tagId').all()
    expect(rows).toEqual([1, 2, 3].flatMap(mediaId => [{mediaId, tagId: 10}, {mediaId, tagId: 11}]))
    expect(db.sqlite.prepare('SELECT COUNT(*) AS n FROM tagsInMedia').get()).toEqual({n: 0})
  } finally { closeTestDb(db) }
})
