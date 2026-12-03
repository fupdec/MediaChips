import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import Database from 'better-sqlite3'
import {afterEach, describe, expect, it, vi} from 'vitest'
import {AUTO_SNAPSHOT_DIR, createLibrarySnapshot, snapshotBeforeRisk} from './librarySnapshots'
import {unpackLibrarySnapshot, writeLibrarySnapshot} from './librarySnapshotWrite'

const roots: string[] = []
afterEach(() => {
  vi.unstubAllEnvs()
  for (const root of roots.splice(0)) fs.rmSync(root, {recursive: true, force: true})
})

function library() {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-snapshots-'))
  roots.push(root)
  const db = new Database(path.join(root, 'db.sqlite'))
  db.pragma('journal_mode = WAL')
  db.exec(`CREATE TABLE media (id INTEGER PRIMARY KEY, name TEXT);
    CREATE TABLE mediaClipEmbeddings (mediaId INTEGER REFERENCES media(id), vector BLOB);
    CREATE TABLE copyDiscoveryItems (id TEXT PRIMARY KEY, path TEXT);
    INSERT INTO media VALUES (1, 'Моя карточка');
    INSERT INTO mediaClipEmbeddings VALUES (1, randomblob(4096));
    INSERT INTO copyDiscoveryItems VALUES ('x', '/a');`)
  const files = () => {
    const dir = path.join(root, AUTO_SNAPSHOT_DIR)
    return fs.existsSync(dir) ? fs.readdirSync(dir).sort() : []
  }
  return {root, db, files}
}

const plenty = () => Number.MAX_SAFE_INTEGER

describe('library snapshots', () => {
  it('writes a compressed copy with user data and without rebuildable rows', async () => {
    const lib = library()
    lib.db.prepare("INSERT INTO media VALUES (2, 'still in the WAL')").run()
    const outcome = await createLibrarySnapshot(lib.root, 'scheduled', {freeBytes: plenty, writer: writeLibrarySnapshot})
    expect(outcome.status).toBe('created')
    const file = (outcome as {file: string}).file
    expect(path.basename(file)).toMatch(/^snapshot-.*-scheduled\.sqlite\.gz$/)
    expect(lib.files()).toEqual([path.basename(file)])

    const unpacked = path.join(lib.root, 'restored.sqlite')
    await unpackLibrarySnapshot(file, unpacked)
    const copy = new Database(unpacked, {readonly: true})
    try {
      expect(copy.prepare('SELECT name FROM media ORDER BY id').all()).toEqual([{name: 'Моя карточка'}, {name: 'still in the WAL'}])
      expect(copy.prepare('SELECT COUNT(*) AS n FROM mediaClipEmbeddings').get()).toEqual({n: 0})
      expect(copy.prepare('SELECT COUNT(*) AS n FROM copyDiscoveryItems').get()).toEqual({n: 0})
    } finally { copy.close() }
    expect(lib.db.prepare('SELECT COUNT(*) AS n FROM mediaClipEmbeddings').get()).toEqual({n: 1})
    lib.db.close()
  })

  it('reuses a fresh snapshot, skips when the disk is nearly full and clears interrupted work files', async () => {
    const lib = library()
    lib.db.close()
    let clock = Date.UTC(2026, 11, 3, 12)
    const now = () => clock
    expect((await createLibrarySnapshot(lib.root, 'purge', {now, freeBytes: plenty, writer: writeLibrarySnapshot, reuseWithinMs: 600_000})).status).toBe('created')
    clock += 60_000
    expect(await createLibrarySnapshot(lib.root, 'merge', {now, freeBytes: plenty, writer: writeLibrarySnapshot, reuseWithinMs: 600_000}))
      .toEqual({status: 'skipped', reason: 'recent'})
    fs.writeFileSync(path.join(lib.root, AUTO_SNAPSHOT_DIR, 'snapshot-x.sqlite.gz.raw.tmp'), 'crash leftover')
    expect(await createLibrarySnapshot(lib.root, 'merge', {now, freeBytes: () => 1024, writer: writeLibrarySnapshot}))
      .toEqual({status: 'skipped', reason: 'low-disk-space'})
    expect(lib.files()).toHaveLength(1)
    expect(await createLibrarySnapshot(path.join(lib.root, 'missing'), 'scheduled')).toEqual({status: 'skipped', reason: 'no-library'})
  })

  it('keeps older snapshots when the database fails the integrity check', async () => {
    const lib = library()
    lib.db.close()
    let clock = Date.UTC(2026, 11, 1)
    const now = () => clock
    const good = await createLibrarySnapshot(lib.root, 'scheduled', {now, freeBytes: plenty, writer: writeLibrarySnapshot})
    clock += 40 * 24 * 3_600_000
    const outcome = await createLibrarySnapshot(lib.root, 'scheduled', {now, freeBytes: plenty, writer: async () => ({status: 'corrupt', detail: 'page 7'})})
    expect(outcome).toEqual({status: 'corrupt', detail: 'page 7'})
    expect(lib.files()).toEqual([path.basename((good as {file: string}).file)])
  })

  it('lets a risky operation go on once the database has been read, and never fails it', async () => {
    vi.stubEnv('MEDIA_CHIPS_AUTO_SNAPSHOTS', '1')
    const lib = library()
    lib.db.close()
    await snapshotBeforeRisk(lib.root, 'purge')
    await vi.waitFor(() => expect(lib.files().filter(name => name.endsWith('-purge.sqlite.gz'))).toHaveLength(1))
    await expect(snapshotBeforeRisk(path.join(lib.root, 'missing'), 'merge')).resolves.toBeUndefined()
    vi.stubEnv('MEDIA_CHIPS_AUTO_SNAPSHOTS', '0')
    await snapshotBeforeRisk(lib.root, 'merge')
    await snapshotBeforeRisk(undefined, 'merge')
  })
})
