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
import {cloudMediaPath} from '../../../shared/cloudAccounts'
import {createHash} from 'crypto'
import type {StorageAliasInput} from '../../../shared/sourceRootMapping'
import {createSettingsRepository} from '../../db/repositories/settings'
import {COPY_SHA256_SETTING} from '../../../shared/copyVerification'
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

  const SECOND = '22222222-2222-4222-8222-222222222222'
  const CLOUD = '33333333-3333-4333-8333-333333333333'

  it.each([
    ['local', 'local'], ['local', 'nas'], ['nas', 'local'], ['nas', 'nas'],
  ] as const)('maps %s to %s without accessing the unavailable previous source', async (fromKind, toKind) => {
    fixture.sqlite.prepare(`INSERT INTO sourceConnections (id, provider, config, credentialRef, createdAt) VALUES (?, 'nas', '{}', 'cred2', '2026')`).run(SECOND)
    const from: StorageAliasInput = fromKind === 'local'
      ? {kind: 'local', rootKey: localRoot} : {kind: 'nas', connectionId: CONNECTION, rootKey: 'old'}
    const to: StorageAliasInput = toKind === 'local'
      ? {kind: 'local', rootKey: nasRoot} : {kind: 'nas', connectionId: SECOND, rootKey: 'new'}
    const oldPath = fromKind === 'local' ? path.join(localRoot, 'clip.mp4') : nasMediaPath(CONNECTION, 'old/clip.mp4')
    const bytes = 'same-bytes-for-playback'
    const card = createMediaRepository(db.drizzle).create({path: oldPath, name: 'clip', mediaTypeId: 1, filesize: bytes.length})
    // A different card recorded only at the destination must not cause reverse access to the old source.
    const destinationOnly = toKind === 'local' ? path.join(nasRoot, 'other.mp4') : nasMediaPath(SECOND, 'new/other.mp4')
    createMediaRepository(db.drizzle).create({path: destinationOnly, name: 'other', mediaTypeId: 1, filesize: 5})
    fs.mkdirSync(path.join(nasRoot, 'new'))
    fs.writeFileSync(path.join(nasRoot, toKind === 'local' ? 'clip.mp4' : 'new/clip.mp4'), bytes)
    fs.rmSync(localRoot, {recursive: true, force: true})

    const opened: StorageAliasInput[] = []
    const guarded: MappingOpen = async (current, alias, signal) => {
      opened.push(alias)
      if (alias.kind === from.kind && (alias.connectionId || '') === (from.connectionId || '') && alias.rootKey === from.rootKey) {
        throw new Error('Previous source is offline')
      }
      return open(current, alias, signal)
    }
    const destinationReads: string[] = []
    const readDestination: OpenCopySource = async (current, filePath, signal) => {
      destinationReads.push(filePath)
      if (filePath === oldPath) throw new Error('Previous source is offline')
      return openCopy(current, filePath, signal)
    }
    const signal = new AbortController().signal
    const input = {left: from, right: to, direction: 'forward' as const}
    expect(await previewStorageRootLink(db, input, signal, guarded)).toMatchObject({linked: 1, missing: 0})
    const result = await confirmStorageRootLink(db, {...input, sample: true}, signal, guarded, readDestination)
    expect(result.report).toMatchObject({linked: 1, sampleMismatch: 0})
    expect(opened.length).toBeGreaterThan(0)
    expect(opened.every(alias => alias.kind === to.kind && alias.rootKey === to.rootKey)).toBe(true)
    expect(destinationReads).not.toContain(oldPath)
    expect(createMediaRepository(db.drizzle).findById(card.id)?.path).toBe(oldPath)
    expect((await selectPlayableCopy(db, card.id, signal, openCopy)).url).toContain('/copies/stream')
  })

  it('compares sampled destination files with saved fingerprints when the previous source is offline', async () => {
    const bytes = 'same-bytes-for-playback'
    const card = writePair('clip.mp4', bytes)
    const mismatch = writePair('other.mp4', bytes, 'X'.repeat(bytes.length))
    for (const id of [card.id, mismatch.id]) {
      fixture.sqlite.prepare('UPDATE media SET contentHash = ? WHERE id = ?').run(createHash('sha256').update(bytes).digest('hex'), id)
    }
    fs.rmSync(localRoot, {recursive: true, force: true})
    const offlineOld: OpenCopySource = async (current, filePath, signal) => {
      if (!filePath.startsWith('nas://')) throw Object.assign(new Error('offline'), {code: 'ENOENT'})
      return openCopy(current, filePath, signal)
    }
    createSettingsRepository(db.drizzle).upsertByOption(COPY_SHA256_SETTING, '1')
    const result = await confirmStorageRootLink(db, {...roots(), direction: 'forward', sample: true},
      new AbortController().signal, open, offlineOld)
    expect(result.report).toMatchObject({linked: 1, sampleMismatch: 1})
    expect(listMediaCopies(db, mismatch.id).copies.some(copy => copy.path.startsWith('nas://'))).toBe(false)
  })

  it('does not save a mapping when the new location is unavailable', async () => {
    writePair('clip.mp4', 'same-bytes-for-playback')
    fs.rmSync(nasRoot, {recursive: true, force: true})
    const input = {
      left: {kind: 'local' as const, rootKey: localRoot},
      right: {kind: 'local' as const, rootKey: nasRoot},
      direction: 'forward' as const,
    }
    await expect(previewStorageRootLink(db, input, new AbortController().signal, open)).rejects.toMatchObject({code: 'destination_unavailable'})
    await expect(confirmStorageRootLink(db, input, new AbortController().signal, open, openCopy)).rejects.toMatchObject({code: 'destination_unavailable'})
    expect(fixture.sqlite.prepare('SELECT COUNT(*) AS n FROM storageSourceAliases').get()).toEqual({n: 0})
  })

  it('resolves cloud destination IDs and maps an offline cloud source by saved filenames', async () => {
    fixture.sqlite.prepare(`INSERT INTO sourceConnections (id, provider, config, credentialRef, createdAt) VALUES (?, 'onedrive', '{}', ?, '2026')`).run(CLOUD, CLOUD)
    const bytes = 'same-bytes-for-playback'
    const card = writePair('clip.mp4', bytes)
    fs.unlinkSync(card.path)
    const cloudFile = {resourceKey: 'file-id', name: 'clip.mp4', size: bytes.length, isDirectory: false, version: '1', contentType: 'video/mp4'}
    const cloudAdapter: SourceReadAdapter = {
      provider: 'onedrive', capabilities: {view: true, seek: true, download: true, move: false, delete: false},
      async stat(key) {
        if (key === 'root') return {...cloudFile, resourceKey: 'root', name: '', isDirectory: true}
        if (key === 'file-id') return cloudFile
        throw new Error('not found')
      },
      async list(key) { return {entries: key === 'root' ? [cloudFile] : []} },
      async read() { return {status: 200, headers: {}, body: Buffer.from(bytes)} },
      close() {},
    }
    const cloudOpen: MappingOpen = async (current, alias, signal) => alias.connectionId === CLOUD
      ? {adapter: cloudAdapter, close() {}} : open(current, alias, signal)
    const cloud: StorageAliasInput = {kind: 'onedrive', connectionId: CLOUD, rootKey: ''}
    const signal = new AbortController().signal
    const result = await confirmStorageRootLink(db, {left: roots().left, right: cloud, direction: 'forward'}, signal, cloudOpen, openCopy)
    expect(result.report.linked).toBe(1)
    expect(listMediaCopies(db, card.id).copies.map(copy => copy.path)).toContain(cloudMediaPath('onedrive', CLOUD, 'file-id'))

    const second = createMediaRepository(db.drizzle).create({
      path: cloudMediaPath('onedrive', CLOUD, 'offline-id'), name: 'offline.mp4', basename: 'offline.mp4',
      mediaTypeId: 1, filesize: bytes.length,
    })
    fs.mkdirSync(path.join(nasRoot, 'nested'))
    fs.writeFileSync(path.join(nasRoot, 'nested', 'offline.mp4'), bytes)
    const offlineCloud: MappingOpen = async (current, alias, abort) => {
      if (alias.connectionId === CLOUD) throw new Error('cloud offline')
      return open(current, alias, abort)
    }
    const fromCloud = await confirmStorageRootLink(db, {
      left: cloud, right: {kind: 'local', rootKey: nasRoot}, direction: 'forward',
    }, signal, offlineCloud, openCopy)
    expect(fromCloud.report.items.find(item => item.mediaId === second.id)).toMatchObject({
      status: 'linked', toPath: path.join(nasRoot, 'nested', 'offline.mp4'),
    })
  })

  describe('non-strict matching', () => {
    const signal = new AbortController().signal
    const card = (relativePath: string, filesize: number) => createMediaRepository(db.drizzle).create({
      path: path.join(localRoot, relativePath), name: path.basename(relativePath), mediaTypeId: 1, filesize,
    })
    const put = (relativePath: string, bytes: string) => {
      const target = path.join(nasRoot, relativePath)
      fs.mkdirSync(path.dirname(target), {recursive: true})
      fs.writeFileSync(target, bytes)
      return target
    }
    const input = (loose = true) => ({
      left: {kind: 'local' as const, rootKey: localRoot}, right: {kind: 'local' as const, rootKey: nasRoot},
      direction: 'forward' as const, ...(loose ? {loose} : {}),
    })
    const copyAt = (mediaId: number, target: string) => listMediaCopies(db, mediaId).copies.find(copy => copy.path === target)

    it('links moved and resized files without fingerprints only when enabled', async () => {
      const moved = card('old/moved.mp4', 11)
      const resized = card('resized.mp4', 5)
      const movedPath = put('new/Moved.MP4', 'moved-bytes')
      const resizedPath = put('resized.mp4', 'other-size-bytes')
      expect(await previewStorageRootLink(db, input(false), signal, open)).toMatchObject({linked: 0, missing: 1, sizeMismatch: 1})

      const preview = await previewStorageRootLink(db, input(), signal, open)
      expect(preview).toMatchObject({linked: 2, inexact: 2, missing: 0, sizeMismatch: 0})
      expect(preview.items.map(item => item.difference).sort()).toEqual(['path', 'size'])

      const result = await confirmStorageRootLink(db, {...input(), sample: true}, signal, open, openCopy)
      expect(result.report).toMatchObject({linked: 2, sampleMismatch: 0})
      expect(copyAt(moved.id, movedPath)?.relationship).toBe('copy')
      expect(copyAt(resized.id, resizedPath)?.relationship).toBe('version')
      expect((await selectPlayableCopy(db, resized.id, signal, openCopy)).url).toContain('/copies/stream')
      // A later import recognizes the linked path in spite of the size.
      expect(mappedImportConflict(db, {kind: 'local', resourceKey: resizedPath, size: 16})).toMatchObject({mediaId: resized.id, status: 'linked'})
      expect(await previewStorageRootLink(db, input(), signal, open)).toMatchObject({linked: 0, alreadyLinked: 2, missing: 0})
    })

    it('keeps exact paths for their own cards and does not guess between equal candidates', async () => {
      const lost = card('a/clip.mp4', 10)
      const owner = card('b/clip.mp4', 10)
      put('b/clip.mp4', 'same-bytes')
      const taken = await previewStorageRootLink(db, input(), signal, open)
      expect(taken.items.find(item => item.mediaId === owner.id)?.status).toBe('linked')
      expect(taken.items.find(item => item.mediaId === lost.id)?.status).toBe('occupied')

      put('c/clip.mp4', 'same-bytes')
      put('d/clip.mp4', 'same-bytes')
      expect((await previewStorageRootLink(db, input(), signal, open)).items.find(item => item.mediaId === lost.id)?.status).toBe('ambiguous')
      put('moved/a/clip.mp4', 'same-bytes')
      expect((await previewStorageRootLink(db, input(), signal, open)).items.find(item => item.mediaId === lost.id))
        .toMatchObject({status: 'linked', difference: 'path', toPath: path.join(nasRoot, 'moved/a/clip.mp4')})
    })

    it('does not link by name alone or link an empty file', async () => {
      card('old/clip.mp4', 10)
      card('empty.mp4', 10)
      put('new/clip.mp4', 'different-size')
      put('empty.mp4', '')
      expect(await previewStorageRootLink(db, input(), signal, open)).toMatchObject({linked: 0, sizeMismatch: 2})
    })

    it('skips unreadable subfolders while looking for moved files', async () => {
      card('old/clip.mp4', 10)
      put('new/clip.mp4', 'same-bytes')
      put('private/other.mp4', 'x')
      const guarded: MappingOpen = async (current, alias, abort) => {
        const opened = await open(current, alias, abort)
        const {adapter} = opened
        return {...opened, adapter: {...adapter, async list(key, token, listSignal) {
          if (path.basename(key) === 'private') throw Object.assign(new Error('denied'), {code: 'EACCES'})
          return adapter.list(key, token, listSignal)
        }}}
      }
      expect(await previewStorageRootLink(db, input(), signal, guarded)).toMatchObject({linked: 1, inexact: 1})
    })
  })
})
