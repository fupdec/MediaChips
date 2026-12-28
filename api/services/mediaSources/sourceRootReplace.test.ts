// @vitest-environment node
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../../db/testUtils/createTestDb'
import {createMediaRepository} from '../../db/repositories/media'
import type {ApiDb} from '../../types/db'
import {nasMediaPath} from '../../../shared/remoteMedia'
import type {SourceObject, SourceReadAdapter} from './adapter'
import {resolveMediaLocation} from './locations'
import {pickReplaceSample, previewSourceRootReplace, replaceSourceRoot} from './sourceRootReplace'
import type {MappingOpen} from './sourceRootMapping'

vi.mock('../mediaCacheInvalidation', () => ({invalidateMediaDerivedCaches: vi.fn()}))

const CONNECTION = '11111111-1111-4111-8111-111111111111'
const OLD_ROOT = '/Volumes/Old disk'

describe.skipIf(process.platform === 'win32')('source root replacement', () => {
  let fixture: TestDb
  let db: ApiDb
  let remote: Map<string, number>
  let stats: number
  const signal = new AbortController().signal
  const roots = {left: {kind: 'local' as const, rootKey: OLD_ROOT}, right: {kind: 'nas' as const, connectionId: CONNECTION, rootKey: 'Media'}}
  const open: MappingOpen = async () => ({adapter: {
    provider: 'nas', capabilities: {view: true, seek: true, download: true, move: false, delete: false},
    async stat(key: string) {
      stats++
      const isDirectory = key === 'Media'
      if (!isDirectory && !remote.has(key)) throw Object.assign(new Error('missing'), {code: 'not_found'})
      return {resourceKey: key, name: key, size: remote.get(key) || 0, isDirectory, version: 'v', contentType: ''} as SourceObject
    },
    async list() { throw new Error('must not list the destination') },
    async read() { throw new Error('must not read files') },
    close() {},
  } as unknown as SourceReadAdapter, close() {}})
  const add = (relative: string, size = 10, remoteName: string | null = relative) => {
    if (remoteName) remote.set(`Media/${remoteName}`, size)
    const row = createMediaRepository(db.drizzle).create({path: `${OLD_ROOT}/${relative}`, name: 'My title', mediaTypeId: 1, filesize: size})
    fixture.sqlite.prepare("UPDATE media SET oshash = 'abc' WHERE id = ?").run(row.id)
    return row
  }
  const card = (id: number) => createMediaRepository(db.drizzle).findById(id)!
  const addCopy = (id: string, mediaId: number, filePath: string, method: string, oshash: string | null = null) => fixture.sqlite.prepare(`INSERT INTO verifiedMediaCopies
    (id, mediaId, path, version, sha256, oshash, verificationMethod, size, contentType, verifiedAt) VALUES (?, ?, ?, 'v0', '', ?, ?, 10, 'video/mp4', '2026')`)
    .run(id, mediaId, filePath, oshash, method)

  beforeEach(() => {
    fixture = createTestDb('source-replace')
    db = {...fixture}
    remote = new Map(); stats = 0
    fixture.sqlite.exec(`INSERT INTO mediaTypes (id, type, name, createdAt, updatedAt) VALUES (1, 'video', 'Videos', '2026', '2026')`)
    fixture.sqlite.prepare(`INSERT INTO sourceConnections (id, provider, config, credentialRef, createdAt) VALUES (?, 'nas', '{}', 'cred', '2026')`).run(CONNECTION)
  })
  afterEach(() => closeTestDb(fixture))

  it('switches a large library with a handful of requests and keeps the cards', async () => {
    const insert = fixture.sqlite.prepare(`INSERT INTO media (path, name, filesize, mediaTypeId, createdAt, updatedAt) VALUES (?, 'x', 10, 1, '2026', '2026')`)
    fixture.sqlite.transaction(() => { for (let i = 0; i < 18_000; i++) {
      insert.run(`${OLD_ROOT}/dir ${i % 300}/${i}.mp4`); remote.set(`Media/dir ${i % 300}/${i}.mp4`, 10)
    } })()
    const first = add('A & B/clip #1.MP4')
    const started = performance.now()
    const result = await replaceSourceRoot(db, roots, signal, open)
    console.info(`replaced ${result.updated} paths in ${Math.round(performance.now() - started)} ms, ${stats} requests`)
    expect(result).toMatchObject({updated: 18_001, occupied: 0, checked: 12, found: 12})
    expect(stats).toBeLessThan(20)
    expect(card(first.id)).toMatchObject({path: nasMediaPath(CONNECTION, 'Media/A & B/clip #1.MP4'), name: 'My title', oshash: 'abc', ext: 'mp4', basename: 'clip #1.MP4'})
    expect(resolveMediaLocation(db, first.id)).toMatchObject({provider: 'nas', location: {resourceKey: 'Media/A & B/clip #1.MP4', version: ''}})
  })

  it('leaves files outside the root alone and does not match a sibling prefix', async () => {
    add('clip.mp4')
    const sibling = createMediaRepository(db.drizzle).create({path: `${OLD_ROOT} 2/clip.mp4`, name: 'x', mediaTypeId: 1, filesize: 10})
    expect((await replaceSourceRoot(db, roots, signal, open)).updated).toBe(1)
    expect(card(sibling.id).path).toBe(`${OLD_ROOT} 2/clip.mp4`)
  })

  it('changes nothing when no checked file is in the new location', async () => {
    const item = add('clip.mp4', 10, null)
    expect(await previewSourceRootReplace(db, roots, signal, open)).toMatchObject({total: 1, checked: 1, found: 0})
    await expect(replaceSourceRoot(db, roots, signal, open)).rejects.toMatchObject({code: 'replace_not_confirmed'})
    expect(card(item.id).path).toBe(`${OLD_ROOT}/clip.mp4`)
  })

  it('explains why sampled files were not confirmed', async () => {
    add('ok.mp4')
    add('gone/clip.mp4', 10, null)
    add('changed.mp4')
    remote.set('Media/changed.mp4', 25)
    const preview = await previewSourceRootReplace(db, roots, signal, open)
    expect(preview).toMatchObject({checked: 3, found: 1})
    expect(preview.missing).toEqual([
      {path: 'gone/clip.mp4', reason: 'missing'},
      {path: 'changed.mp4', reason: 'size', savedSize: 10, foundSize: 25},
    ])
  })

  it('uses the Unicode form of the new location', async () => {
    const item = add('Йод.mp4'.normalize('NFD'), 10, 'Йод.mp4'.normalize('NFC'))
    await replaceSourceRoot(db, roots, signal, open)
    expect(card(item.id).path).toBe(nasMediaPath(CONNECTION, `Media/${'Йод.mp4'.normalize('NFC')}`))
  })

  it('does not take a path that belongs to another card', async () => {
    const item = add('taken.mp4')
    add('free.mp4')
    createMediaRepository(db.drizzle).create({path: nasMediaPath(CONNECTION, 'Media/taken.mp4', 'a'.repeat(64)), name: 'x', mediaTypeId: 1, filesize: 10})
    expect(await replaceSourceRoot(db, roots, signal, open)).toMatchObject({updated: 1, occupied: 1})
    expect(card(item.id).path).toBe(`${OLD_ROOT}/taken.mp4`)
  })

  it('collapses a pair matched earlier and keeps the fingerprint and preference', async () => {
    const item = add('clip.mp4')
    addCopy('old', item.id, item.path, 'oshash', 'abc')
    addCopy('new', item.id, nasMediaPath(CONNECTION, 'Media/clip.mp4'), 'mapped')
    fixture.sqlite.prepare('INSERT INTO mediaCopyPreferences (mediaId, copyId) VALUES (?, ?)').run(item.id, 'new')
    await replaceSourceRoot(db, roots, signal, open)
    expect(fixture.sqlite.prepare('SELECT id, path, oshash FROM verifiedMediaCopies').all())
      .toEqual([{id: 'old', path: nasMediaPath(CONNECTION, 'Media/clip.mp4'), oshash: 'abc'}])
    expect(fixture.sqlite.prepare('SELECT copyId FROM mediaCopyPreferences').get()).toEqual({copyId: 'old'})
  })

  it('keeps inherited folder chips and folder galleries', async () => {
    const item = add('Trip/clip.mp4')
    fixture.sqlite.exec(`INSERT INTO folderPaths (id, path, createdAt, updatedAt) VALUES (1, '${OLD_ROOT}/Trip', '2026', '2026');
      INSERT INTO tagsInFolders (folderId, tagId, metaId) VALUES (1, 5, 6);
      INSERT INTO galleries (id, title, kind, path, createdAt, updatedAt) VALUES (1, 'Trip', 'folder', '${OLD_ROOT}/Trip', '2026', '2026')`)
    await replaceSourceRoot(db, roots, signal, open)
    expect(fixture.sqlite.prepare('SELECT * FROM tagsInMedia').all()).toEqual([{mediaId: item.id, tagId: 5, metaId: 6}])
    expect(fixture.sqlite.prepare('SELECT path FROM galleries').get()).toEqual({path: nasMediaPath(CONNECTION, 'Media/Trip')})
  })

  it('can be undone by swapping the locations', async () => {
    const item = add('Trip/clip.mp4')
    await replaceSourceRoot(db, roots, signal, open)
    const fs = await import('fs'), os = await import('os'), path = await import('path')
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-replace-'))
    try {
      fs.mkdirSync(path.join(root, 'Trip')); fs.writeFileSync(path.join(root, 'Trip/clip.mp4'), '0123456789')
      const {openAliasSource} = await import('./sourceRootMapping')
      await replaceSourceRoot(db, {left: roots.right, right: {kind: 'local', rootKey: root}}, signal, openAliasSource)
      expect(card(item.id).path).toBe(path.join(root, 'Trip/clip.mp4'))
      expect(fixture.sqlite.prepare('SELECT COUNT(*) AS n FROM mediaLocations').get()).toEqual({n: 0})
    } finally { fs.rmSync(root, {recursive: true, force: true}) }
  })

  it('rejects cloud folders and nested roots', async () => {
    await expect(previewSourceRootReplace(db, {...roots, right: {kind: 'gdrive', connectionId: CONNECTION, rootKey: ''}}, signal, open))
      .rejects.toMatchObject({code: 'replace_unsupported'})
    await expect(previewSourceRootReplace(db, {...roots, right: {kind: 'local', rootKey: `${OLD_ROOT}/sub`}}, signal, open))
      .rejects.toMatchObject({code: 'overlapping_roots'})
  })

  it('samples across the whole list and favours names with composed letters', () => {
    const items = Array.from({length: 100}, (_, index) => ({relativePath: `${index}.mp4`}))
    const sample = pickReplaceSample([...items, {relativePath: 'ё.mp4'}])
    expect(sample).toHaveLength(12)
    expect(sample[0].relativePath).toBe('ё.mp4')
    expect(Number.parseInt(sample[sample.length - 1].relativePath, 10)).toBeGreaterThan(80)
  })
})
