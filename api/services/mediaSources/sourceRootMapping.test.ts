// @vitest-environment node
import fs from 'fs'
import os from 'os'
import path from 'path'
import {Readable} from 'stream'
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../../db/testUtils/createTestDb'
import {createMediaRepository} from '../../db/repositories/media'
import type {ApiDb} from '../../types/db'
import {nasMediaPath} from '../../../shared/remoteMedia'
import {createLocalOriginalAdapter} from './localAdapter'
import {listMediaCopies, selectPlayableCopy, type OpenCopySource} from './copies'
import {
  confirmStorageRootLink, mappedImportConflict, previewStorageRootLink, setPreferredStorageAlias,
} from './sourceRootMapping'
import type {SourceReadAdapter} from './adapter'
import type {MappingOpen} from './sourceRootMapping'
import {remapLocalVolumeMount} from './localVolumeRemap'

vi.mock('../mediaCacheInvalidation', () => ({invalidateMediaDerivedCaches: vi.fn()}))

const CONNECTION = '11111111-1111-4111-8111-111111111111'

describe('source root mapping', () => {
  let fixture: TestDb
  let db: ApiDb
  let localRoot: string
  let nasRoot: string
  let open: MappingOpen
  let openCopy: OpenCopySource

  beforeEach(() => {
    fixture = createTestDb('source-mapping')
    db = {...fixture}
    fixture.sqlite.exec(`INSERT INTO mediaTypes (id, type, name, createdAt, updatedAt) VALUES (1, 'video', 'Videos', '2026', '2026')`)
    fixture.sqlite.prepare(`INSERT INTO sourceConnections (id, provider, config, credentialRef, createdAt) VALUES (?, 'nas', '{}', 'cred', '2026')`).run(CONNECTION)
    localRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-map-local-'))
    nasRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-map-nas-'))
    const local = createLocalOriginalAdapter()
    const remote: SourceReadAdapter = {
      provider: 'nas', capabilities: {view: true, seek: true, download: true, move: false, delete: false},
      async stat(key) {
        const filename = path.join(nasRoot, key)
        const stat = fs.statSync(filename)
        return {resourceKey: key, name: path.basename(key), size: stat.size, isDirectory: stat.isDirectory(),
          version: `${stat.size}:${stat.mtimeMs}`, contentType: 'video/mp4'}
      },
      async list() { return {entries: []} },
      async read(key) { return {status: 200, headers: {}, body: Readable.from([fs.readFileSync(path.join(nasRoot, key))])} },
      close() {},
    }
    open = async (_db, alias) => alias.kind === 'local'
      ? {adapter: local, close() {}}
      : {adapter: remote, close() {}}
    openCopy = async (_db, filePath) => {
      if (filePath.startsWith('nas://')) {
        const key = filePath.split('/').slice(3).join('/').replace(/\?.*$/, '')
        return {adapter: remote, key: decodeURIComponent(key)}
      }
      return {adapter: local, key: filePath}
    }
  })
  afterEach(() => {
    closeTestDb(fixture)
    fs.rmSync(localRoot, {recursive: true, force: true})
    fs.rmSync(nasRoot, {recursive: true, force: true})
  })

  const writePair = (name: string, localBytes: string, nasBytes = localBytes) => {
    const localPath = path.join(localRoot, name)
    fs.writeFileSync(localPath, localBytes)
    fs.writeFileSync(path.join(nasRoot, name), nasBytes)
    return createMediaRepository(db.drizzle).create({path: localPath, name, mediaTypeId: 1, filesize: localBytes.length})
  }
  const roots = () => ({
    left: {kind: 'local' as const, rootKey: localRoot},
    right: {kind: 'nas' as const, connectionId: CONNECTION, rootKey: ''},
  })

  it('links matching relative paths by size without hashing every file', async () => {
    const card = writePair('clip.mp4', 'same-bytes')
    const preview = await previewStorageRootLink(db, roots(), new AbortController().signal, open)
    expect(preview).toMatchObject({linked: 1, sizeMismatch: 0, missing: 0})
    const result = await confirmStorageRootLink(db, roots(), new AbortController().signal, open, openCopy)
    expect(result.report.linked).toBe(1)
    expect(createMediaRepository(db.drizzle).findById(card.id)?.path).toBe(card.path)
    const copies = listMediaCopies(db, card.id).copies.map(copy => copy.path).sort()
    expect(copies).toEqual([card.path, nasMediaPath(CONNECTION, 'clip.mp4')].sort())
    expect(fixture.sqlite.prepare('SELECT COUNT(*) AS n FROM media').get()).toEqual({n: 1})
  })

  it('reports a size mismatch and does not attach the other path', async () => {
    const card = writePair('clip.mp4', 'short', 'much-longer-bytes')
    const result = await confirmStorageRootLink(db, roots(), new AbortController().signal, open, openCopy)
    expect(result.report.sizeMismatch).toBe(1)
    expect(result.report.linked).toBe(0)
    expect(listMediaCopies(db, card.id).copies).toHaveLength(1)
  })

  it('does not create a second card when importing a mapped NAS path', async () => {
    const card = writePair('clip.mp4', 'same-bytes')
    await confirmStorageRootLink(db, roots(), new AbortController().signal, open, openCopy)
    expect(mappedImportConflict(db, {kind: 'nas', connectionId: CONNECTION, resourceKey: 'clip.mp4', size: 10}))
      .toMatchObject({mediaId: card.id, status: 'linked'})
    expect(mappedImportConflict(db, {kind: 'nas', connectionId: CONNECTION, resourceKey: 'clip.mp4', size: 99}))
      .toMatchObject({mediaId: card.id, status: 'size_mismatch'})
  })

  it('opens the NAS copy when the local mount is gone and prefers the chosen alias', async () => {
    const card = writePair('clip.mp4', 'same-bytes-for-playback')
    const mapped = await confirmStorageRootLink(db, roots(), new AbortController().signal, open, openCopy)
    const nasAlias = mapped.source.aliases.find(alias => alias.kind === 'nas')!
    setPreferredStorageAlias(db, mapped.source.id, nasAlias.id)
    fs.unlinkSync(card.path)
    const playable = await selectPlayableCopy(db, card.id, new AbortController().signal, openCopy)
    expect(playable.url).toContain('/copies/stream')
    const preferred = listMediaCopies(db, card.id)
    expect(preferred.copies.some(copy => copy.path.startsWith('nas://'))).toBe(true)
  })

  it('stops preview when the request is aborted instead of marking files missing', async () => {
    writePair('clip.mp4', 'same-bytes')
    const controller = new AbortController()
    const blocked: MappingOpen = async (current, alias, signal) => {
      const opened = await open(current, alias, signal)
      return {
        adapter: {
          ...opened.adapter,
          async stat() {
            controller.abort()
            signal.throwIfAborted()
            throw new Error('unreachable')
          },
        },
        close: opened.close,
      }
    }
    await expect(previewStorageRootLink(db, roots(), controller.signal, blocked)).rejects.toThrow()
    expect(fixture.sqlite.prepare('SELECT COUNT(*) AS n FROM storageSourceAliases').get()).toEqual({n: 0})
  })

  it('does not map roots when confirm is aborted during inspection', async () => {
    writePair('clip.mp4', 'same-bytes')
    const controller = new AbortController()
    controller.abort()
    await expect(confirmStorageRootLink(db, roots(), controller.signal, open, openCopy)).rejects.toThrow()
    expect(fixture.sqlite.prepare('SELECT COUNT(*) AS n FROM storageSourceAliases').get()).toEqual({n: 0})
  })

  it('keeps volume remap rewriting local alias roots without touching NAS aliases', async () => {
    writePair('clip.mp4', 'same-bytes')
    await confirmStorageRootLink(db, roots(), new AbortController().signal, open, openCopy)
    const moved = `${localRoot}-remount`
    fs.renameSync(localRoot, moved)
    remapLocalVolumeMount(db, 'vol', localRoot, moved)
    const aliases = fixture.sqlite.prepare('SELECT kind, rootKey FROM storageSourceAliases ORDER BY kind').all() as Array<{kind: string; rootKey: string}>
    expect(aliases).toEqual([
      {kind: 'local', rootKey: moved},
      {kind: 'nas', rootKey: ''},
    ])
    fs.renameSync(moved, localRoot)
  })
})
