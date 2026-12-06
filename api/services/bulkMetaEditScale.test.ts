/**
 * @vitest-environment node
 *
 * Measurements for bulk meta editing at 1k / 10k / 20k / 100k media, with change history on
 * (as in the app). applyBulkMetaEdit runs as one synchronous SQLite transaction, so its duration
 * is also how long the server's event loop is blocked. `chunk500Ms` is the same edit on 500 ids:
 * roughly the longest pause per batch if the edit ran as a bulk job instead.
 * Run: MC_SCALE_BULK=1 npx vitest run api/services/bulkMetaEditScale.test.ts
 * Prints a table; budgets are generous regression guards, not performance promises.
 */
import {afterEach, describe, expect, it} from 'vitest'
import {closeTestDb} from '../db/testUtils/createTestDb'
import {seedMediaFixture, type SeedMediaFixtureResult} from '../db/testUtils/seedMediaFixture'
import {installChangeHistory} from '../db/changeHistory'
import {applyBulkMetaEdit} from './bulkMetaEdit'
import type {ApiDb} from '../types/db'
import type {BulkMetaEditOptions} from '../types/bulkMetaEdit'

const enabled = process.env.MC_SCALE_BULK === '1'
const SIZES = [1_000, 10_000, 20_000, 100_000]
const TAGS_META = 1
const SCORE_META = 2
const rows: Record<string, number | string>[] = []

const ms = (t0: number) => Math.round((performance.now() - t0) * 10) / 10

type Scenario = {name: string; edit: (ids: number[]) => BulkMetaEditOptions}

const SCENARIOS: Scenario[] = [
  {name: 'rating (preset)', edit: ids => ({itemType: 'media', itemIds: ids, presetChanges: [{field: 'rating', editType: 2, value: 4}]})},
  {name: 'add 1 tag', edit: ids => ({itemType: 'media', itemIds: ids, changes: [{metaId: TAGS_META, metaType: 'array', editType: 3, value: [10]}]})},
  {name: 'replace 3 tags', edit: ids => ({itemType: 'media', itemIds: ids, changes: [{metaId: TAGS_META, metaType: 'array', editType: 2, value: [4, 5, 6]}]})},
  {name: 'remove tags', edit: ids => ({itemType: 'media', itemIds: ids, changes: [{metaId: TAGS_META, metaType: 'array', editType: 1, value: []}]})},
  {name: 'set value', edit: ids => ({itemType: 'media', itemIds: ids, changes: [{metaId: SCORE_META, metaType: 'number', editType: 2, value: 7}]})},
]

/** Every media starts with 3 tags and one value, like a library that was already tagged. */
function seedMeta(fixture: SeedMediaFixtureResult, ids: number[]) {
  const {sqlite} = fixture
  sqlite.exec(`
    INSERT INTO meta (id, name, type, createdAt, updatedAt) VALUES
      (${TAGS_META}, 'Tags', 'array', '2026', '2026'), (${SCORE_META}, 'Score', 'number', '2026', '2026');
  `)
  const tag = sqlite.prepare("INSERT INTO tags (id, name, metaId, createdAt, updatedAt) VALUES (?, ?, ?, '2026', '2026')")
  const link = sqlite.prepare('INSERT INTO tagsInMedia (mediaId, metaId, tagId) VALUES (?, ?, ?)')
  const value = sqlite.prepare('INSERT INTO valuesInMedia (mediaId, metaId, value) VALUES (?, ?, ?)')
  sqlite.transaction(() => {
    for (let id = 1; id <= 10; id++) tag.run(id, `Tag ${id}`, TAGS_META)
    for (const id of ids) {
      for (const tagId of [1, 2, 3]) link.run(id, TAGS_META, tagId)
      value.run(id, SCORE_META, '1')
    }
  })()
}

describe.skipIf(!enabled)('bulk meta edit at scale', () => {
  const fixtures: SeedMediaFixtureResult[] = []
  afterEach(() => {
    while (fixtures.length) closeTestDb(fixtures.pop()!)
  })

  for (const count of SIZES) {
    it(`${count} files`, async () => {
      const fixture = seedMediaFixture({count, pathPrefix: '/fixture/media'})
      fixtures.push(fixture)
      installChangeHistory(fixture.sqlite)
      const db = fixture as unknown as ApiDb
      const ids = (fixture.sqlite.prepare('SELECT id FROM media ORDER BY id').all() as {id: number}[]).map(r => r.id)
      seedMeta(fixture, ids)

      const row: Record<string, number | string> = {files: count}
      let total = 0
      for (const scenario of SCENARIOS) {
        // Chunk first: it touches ids that the full run then edits again, which keeps the full run honest.
        let t0 = performance.now()
        await applyBulkMetaEdit(db, scenario.edit(ids.slice(0, 500)))
        const chunkMs = ms(t0)

        t0 = performance.now()
        await applyBulkMetaEdit(db, scenario.edit(ids))
        const fullMs = ms(t0)
        total += fullMs
        row[scenario.name] = fullMs
        if (count === SIZES[SIZES.length - 1]) row[`${scenario.name} /500`] = chunkMs
        expect(fullMs).toBeLessThan(120_000)
      }
      row.historyRows = Number((fixture.sqlite.prepare('SELECT COUNT(*) AS n FROM changeHistory').get() as {n: number}).n)
      row.totalMs = Math.round(total)
      rows.push(row)
    }, 600_000)
  }

  it('prints the table', () => {
    console.table(rows)
  })
})
