import {expect, it} from 'vitest'
import {compareBackupFileNames} from './backupSorting'

it('sorts by the actual file name instead of the date field', () => {
  const entries = [
    {name: 'backup-10.zip', date: '2020-01-01'},
    {name: 'backup-2.zip', date: '2026-01-01'},
  ]
  expect([...entries].sort(compareBackupFileNames).map(entry => entry.name))
    .toEqual(['backup-2.zip', 'backup-10.zip'])
})

it('supports older responses containing only the file stem in date', () => {
  expect(compareBackupFileNames({date: '2026-11-05T20-00-00'}, {date: '2026-11-04T20-00-00'})).toBeGreaterThan(0)
})

it('sorts automatic copies by their time among manual backups', () => {
  const entries = [
    {date: 'auto--snapshot-2026-12-03T10-00-00-000Z-merge.sqlite.gz', name: 'snapshot-2026-12-03T10-00-00-000Z-merge.sqlite.gz', createdAt: '2026-12-03T10:00:00.000Z', auto: true},
    {date: '2026-12-04T09-00-00.000Z-uuid', name: '2026-12-04T09-00-00.000Z-uuid.zip'},
    {date: '2026-12-02T09-00-00.000Z-uuid', name: '2026-12-02T09-00-00.000Z-uuid.zip'},
  ]
  expect([...entries].sort(compareBackupFileNames).map(entry => entry.date.slice(0, 16)))
    .toEqual(['2026-12-02T09-00', 'auto--snapshot-2', '2026-12-04T09-00'])
})
