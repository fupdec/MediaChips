import {expect, it} from 'vitest'
import {backupTime, compareBackupFileNames, formatBackupAge} from './backupSorting'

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

it('sorts current and older name formats by time', () => {
  const entries = [
    {date: '2026-12-03T06-16-09.106Z-980f89ea', name: '2026-12-03T06-16-09.106Z-980f89ea.zip'},
    {date: '2026.08.29 23-02-42', name: '2026.08.29 23-02-42.zip'},
    {date: 'auto--pre-upgrade-2026-11-01T10-00-00-000Z.sqlite', createdAt: '2026-11-01T10:00:00.000Z', auto: true},
  ]
  expect([...entries].sort(compareBackupFileNames).map(entry => entry.date.slice(0, 10)))
    .toEqual(['2026.08.29', 'auto--pre-', '2026-12-03'])
})

it('reads the time from older names when the server sends none', () => {
  expect(backupTime({date: '2026-12-03T06-16-09.106Z-uuid'})).toBe(Date.parse('2026-12-03T06:16:09.106Z'))
  expect(backupTime({date: '2026.08.29 23-02-42'})).toBe(new Date(2026, 7, 29, 23, 2, 42).getTime())
  expect(backupTime({date: 'my backup'})).toBeNull()
})

it('describes the age in words', () => {
  const now = Date.parse('2026-12-03T12:00:00Z')
  expect(formatBackupAge(now - 20_000, now, 'en')).toBe('now')
  expect(formatBackupAge(now - 5 * 60_000, now, 'en')).toBe('5 minutes ago')
  expect(formatBackupAge(now - 3600_000, now, 'en')).toBe('1 hour ago')
  expect(formatBackupAge(now - 26 * 3600_000, now, 'en')).toBe('yesterday')
  expect(formatBackupAge(now - 15 * 24 * 3600_000, now, 'en')).toBe('2 weeks ago')
  expect(formatBackupAge(now - 3600_000, now, 'ru')).toBe('1 час назад')
})
