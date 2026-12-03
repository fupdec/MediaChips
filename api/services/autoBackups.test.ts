import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import Database from 'better-sqlite3'
import {afterEach, describe, expect, it} from 'vitest'
import {AUTO_BACKUP_ID_PREFIX, autoBackupFile, listAutoBackups, manualBackupCreatedAt, stageAutoBackup} from './autoBackups'
import {createLibrarySnapshot} from './librarySnapshots'
import {writeLibrarySnapshot} from './librarySnapshotWrite'

const roots: string[] = []
afterEach(() => { for (const root of roots.splice(0)) fs.rmSync(root, {recursive: true, force: true}) })

function library() {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-auto-backups-'))
  roots.push(root)
  new Database(path.join(root, 'db.sqlite')).exec("CREATE TABLE media (id INTEGER PRIMARY KEY, name TEXT); INSERT INTO media VALUES (1, 'kept')").close()
  return root
}

describe('automatic copies in the backups list', () => {
  it('lists snapshots and pre-upgrade copies with their time, and nothing else', async () => {
    const root = library()
    await createLibrarySnapshot(root, 'merge', {now: () => Date.UTC(2026, 11, 3, 10), freeBytes: () => Number.MAX_SAFE_INTEGER, writer: writeLibrarySnapshot})
    const dir = path.join(root, 'backups', 'auto')
    fs.copyFileSync(path.join(root, 'db.sqlite'), path.join(dir, 'pre-upgrade-2026-12-01T08-30-00-000Z.sqlite'))
    fs.writeFileSync(path.join(dir, 'notes.txt'), 'x')
    const entries = listAutoBackups(root).sort((a, b) => a.createdAt!.localeCompare(b.createdAt!))
    expect(entries.map(({date, auto, createdAt, kind, reason}) => ({date, auto, createdAt, kind, reason}))).toEqual([
      {date: `${AUTO_BACKUP_ID_PREFIX}pre-upgrade-2026-12-01T08-30-00-000Z.sqlite`, auto: true, createdAt: '2026-12-01T08:30:00.000Z', kind: 'pre-upgrade', reason: undefined},
      {date: `${AUTO_BACKUP_ID_PREFIX}snapshot-2026-12-03T10-00-00-000Z-merge.sqlite.gz`, auto: true, createdAt: '2026-12-03T10:00:00.000Z', kind: 'snapshot', reason: 'merge'},
    ])
    expect(listAutoBackups(path.join(root, 'missing'))).toEqual([])
  })

  it('resolves only ids of existing automatic copies', () => {
    const root = library()
    expect(autoBackupFile(root, `${AUTO_BACKUP_ID_PREFIX}../../db.sqlite`)).toBeNull()
    expect(autoBackupFile(root, `${AUTO_BACKUP_ID_PREFIX}notes.txt`)).toBeNull()
    expect(autoBackupFile(root, 'snapshot-2026-12-03T10-00-00-000Z-merge.sqlite.gz')).toBeNull()
    expect(autoBackupFile(root, `${AUTO_BACKUP_ID_PREFIX}snapshot-2026-12-03T10-00-00-000Z-merge.sqlite.gz`)).toBeNull()
  })

  it('stages a compressed snapshot and a plain copy, and rejects a broken one', async () => {
    const root = library()
    const outcome = await createLibrarySnapshot(root, 'scheduled', {freeBytes: () => Number.MAX_SAFE_INTEGER, writer: writeLibrarySnapshot})
    for (const file of [(outcome as {file: string}).file, path.join(root, 'db.sqlite')]) {
      const stage = await stageAutoBackup(file, root)
      const db = new Database(path.join(stage, 'db.sqlite'), {readonly: true})
      try { expect(db.prepare('SELECT name FROM media').all()).toEqual([{name: 'kept'}]) } finally { db.close() }
      fs.rmSync(stage, {recursive: true, force: true})
    }
    const broken = path.join(root, 'broken.sqlite')
    fs.writeFileSync(broken, 'not a database')
    await expect(stageAutoBackup(broken, root)).rejects.toThrow()
    expect(fs.readdirSync(root).filter(name => name.startsWith('.restore'))).toEqual([])
  })
})

it('reads when a ZIP backup was made from its name', () => {
  const mtime = Date.parse('2027-01-01T00:00:00Z')
  expect(manualBackupCreatedAt('2026-12-03T06-16-09.106Z-980f89ea.zip', mtime)).toBe('2026-12-03T06:16:09.106Z')
  expect(manualBackupCreatedAt('2026.08.29 23-02-42.zip', mtime)).toBe(new Date(2026, 7, 29, 23, 2, 42).toISOString())
  expect(manualBackupCreatedAt('imported.zip', mtime)).toBe('2027-01-01T00:00:00.000Z')
})
