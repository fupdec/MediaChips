// @vitest-environment node
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../../db/testUtils/createTestDb'
import {createMediaRepository} from '../../db/repositories/media'
import type {ApiDb} from '../../types/db'
import {createCopyDiscoveryService} from './copyDiscovery'
import {createCopyDiscoveryAutomation} from './copyDiscoveryAutomation'
import {rememberCopyDiscoveryRoot} from './copyDiscoveryTriggers'
import {copyCandidates, openCopySource} from './copies'
import {pathIsInside, type LocalVolumeRuntime} from './localVolumeIdentity'
import {needsVolumeCheck, reconcileLocalVolumes} from './localVolumeRemap'

describe('local volume remount discovery', () => {
  let fixture: TestDb, db: ApiDb, workspace: string, mount: string
  let volumeId: string, currentMount: string | null
  const services: Array<ReturnType<typeof createCopyDiscoveryService>> = []
  const workers: Array<ReturnType<typeof createCopyDiscoveryAutomation>> = []

  const runtime = (): LocalVolumeRuntime => ({
    async read(targetPath) {
      if (!currentMount) return null
      try { if (!fs.existsSync(targetPath) || !pathIsInside(targetPath, currentMount)) return null } catch { return null }
      return {id: volumeId, mountPath: currentMount}
    },
    async list() {
      if (!currentMount || !fs.existsSync(currentMount)) return []
      return [{id: volumeId, mountPath: currentMount}]
    },
  })

  const writeMedia = (root: string, name: string, bytes = 'the same media contents') => {
    const filename = path.join(root, name)
    fs.mkdirSync(path.dirname(filename), {recursive: true})
    fs.writeFileSync(filename, bytes)
    return filename
  }

  beforeEach(() => {
    fixture = createTestDb('copy-volumes'); db = {...fixture}
    workspace = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-copy-volumes-'))
    mount = path.join(workspace, 'mount-a')
    fs.mkdirSync(mount)
    volumeId = 'volume-uuid-1'
    currentMount = mount
    fixture.sqlite.exec("INSERT INTO mediaTypes (id,type,name,createdAt,updatedAt) VALUES (1,'video','Videos','2026','2026')")
  })
  afterEach(() => {
    services.splice(0).forEach(service => service.dispose())
    workers.splice(0).forEach(worker => worker.dispose())
    closeTestDb(fixture)
    fs.rmSync(workspace, {recursive: true, force: true})
  })

  async function seedLibrary() {
    const original = writeMedia(mount, 'original.mp4')
    const copy = writeMedia(mount, path.join('Copies', 'renamed.mp4'))
    const card = createMediaRepository(db.drizzle).create({
      path: original, name: 'Keep this title', rating: 4, filesize: fs.statSync(original).size, mediaTypeId: 1,
    })
    const discovery = createCopyDiscoveryService(db, {volumes: runtime()})
    services.push(discovery)
    const job = discovery.create({roots: [{key: path.join(mount, 'Copies')}]})
    await discovery.tick()
    expect(discovery.job(job.id).state).toBe('completed')
    expect(copyCandidates(db, card.id).map(row => row.path).sort()).toEqual([original, copy].sort())
    await reconcileLocalVolumes(db, runtime())
    return {card, original, copy, discovery}
  }

  it('ignores paused folders and UNC shares while learning active local folders', async () => {
    const insert = fixture.sqlite.prepare("INSERT INTO watchedFolders (path, watch, createdAt, updatedAt) VALUES (?, ?, '2026', '2026')")
    insert.run(mount, 0)
    insert.run('\\\\server\\share\\Videos', 1)
    insert.run('//server/share/Movies', 1)
    expect(needsVolumeCheck(db)).toBe(false)
    fixture.sqlite.prepare('UPDATE watchedFolders SET watch = 1 WHERE path = ?').run(mount)
    expect(needsVolumeCheck(db)).toBe(true)
    await reconcileLocalVolumes(db, runtime())
    expect(fixture.sqlite.prepare('SELECT id FROM localVolumes').get()).toEqual({id: volumeId})
  })

  it('skips empty libraries and detects a changed mount without a monitored folder', async () => {
    let time = 0
    const volumes = runtime()
    const list = vi.spyOn(volumes, 'list')
    const worker = createCopyDiscoveryAutomation(db, {create: () => ({id: 'unused'})}, {
      now: () => time, volumes, probe: async () => null,
    })
    workers.push(worker)
    await worker.tick()
    expect(list).not.toHaveBeenCalled()
    const {card} = await seedLibrary()
    fixture.sqlite.exec('DELETE FROM copyDiscoveryAutoRoots')
    time += 60_000
    await worker.tick()
    expect(list).toHaveBeenCalledTimes(1)
    currentMount = path.join(workspace, 'new-letter')
    fs.renameSync(mount, currentMount)
    for (let i = 0; i < 11; i++) {
      time += 5000
      await worker.tick()
    }
    expect(list).toHaveBeenCalledTimes(1)
    time += 5000
    await worker.tick()
    expect(list).toHaveBeenCalledTimes(2)
    expect(createMediaRepository(db.drizzle).findById(card.id)?.path).toBe(path.join(currentMount, 'original.mp4'))
  })

  it('binds unassigned copies across page boundaries without skipping rows', async () => {
    const {card} = await seedLibrary()
    const insert = fixture.sqlite.prepare(`INSERT INTO verifiedMediaCopies
      (id, mediaId, path, version, sha256, size, contentType, verifiedAt)
      VALUES (?, ?, ?, 'v1', 'hash', 1, 'video/mp4', '2026')`)
    for (let i = 0; i < 130; i++) {
      insert.run(String(i), card.id, writeMedia(mount, 'file-' + i + '.mp4'))
    }
    await reconcileLocalVolumes(db, runtime())
    expect(fixture.sqlite.prepare('SELECT COUNT(*) AS n FROM verifiedMediaCopies WHERE volumeId = ?').get(volumeId)).toEqual({n: 132})
  })

  it('does not probe bound files or write unchanged bindings during reconciliation', async () => {
    const {original, copy} = await seedLibrary()
    const changes = () => fixture.sqlite.prepare('SELECT total_changes() AS n').get()
    const before = changes()
    const access = vi.spyOn(fs.promises, 'access')
    try {
      await reconcileLocalVolumes(db, runtime())
      expect(access).not.toHaveBeenCalledWith(original)
      expect(access).not.toHaveBeenCalledWith(copy)
      expect(changes()).toEqual(before)
    } finally { access.mockRestore() }
  })

  it('records a persistent volume id while the mount path stays the same', async () => {
    const {card, original, copy} = await seedLibrary()
    expect(fixture.sqlite.prepare('SELECT id, mountPath FROM localVolumes').get()).toEqual({id: volumeId, mountPath: mount})
    expect(fixture.sqlite.prepare('SELECT volumeId, relativePath, path FROM media WHERE id = ?').get(card.id))
      .toEqual({volumeId, relativePath: 'original.mp4', path: original})
    expect(fixture.sqlite.prepare('SELECT volumeId, relativePath, path FROM verifiedMediaCopies WHERE path = ?').get(copy))
      .toMatchObject({volumeId, relativePath: path.join('Copies', 'renamed.mp4'), path: copy})
    await reconcileLocalVolumes(db, runtime())
    expect(createMediaRepository(db.drizzle).findById(card.id)?.path).toBe(original)
    expect(fs.existsSync(original) && fs.existsSync(copy)).toBe(true)
  })

  it('finds known copies after the same volume returns at a new mount path', async () => {
    const {card, original, copy, discovery} = await seedLibrary()
    const nextMount = path.join(workspace, 'mount-b')
    fs.renameSync(mount, nextMount)
    currentMount = nextMount
    const movedOriginal = path.join(nextMount, 'original.mp4')
    const movedCopy = path.join(nextMount, 'Copies', 'renamed.mp4')

    const result = await reconcileLocalVolumes(db, runtime())
    expect(result.remapped).toEqual([{id: volumeId, from: mount, to: nextMount}])
    expect(createMediaRepository(db.drizzle).findById(card.id)).toMatchObject({id: card.id, path: movedOriginal, name: 'Keep this title'})
    expect(copyCandidates(db, card.id).map(row => row.path).sort()).toEqual([movedOriginal, movedCopy].sort())
    expect(fixture.sqlite.prepare('SELECT path FROM verifiedMediaCopies WHERE mediaId = ? AND path = ?').get(card.id, movedCopy)).toBeTruthy()
    expect(fs.readFileSync(movedOriginal, 'utf8')).toBe('the same media contents')
    expect(fs.existsSync(original) || fs.existsSync(copy)).toBe(false)

    const opened = await openCopySource(db, original, new AbortController().signal)
    try { expect((await opened.adapter.stat(opened.key)).size).toBe(fs.statSync(movedOriginal).size) }
    finally { opened.adapter.close() }

    const job = discovery.create({roots: [{key: path.join(nextMount, 'Copies')}]})
    await discovery.tick()
    expect(discovery.job(job.id).counts.existing).toBe(1)
    expect(discovery.job(job.id).counts.attached || 0).toBe(0)
    expect(copyCandidates(db, card.id)).toHaveLength(2)
    expect(fixture.sqlite.prepare('SELECT COUNT(*) AS n FROM media').get()).toEqual({n: 1})
  })

  it('keeps cards and copy rows when the volume is missing', async () => {
    const {card, original, copy} = await seedLibrary()
    const hidden = path.join(workspace, 'unplugged')
    fs.renameSync(mount, hidden)
    currentMount = null

    const result = await reconcileLocalVolumes(db, runtime())
    expect(result.missing).toEqual([volumeId])
    expect(result.remapped).toEqual([])
    expect(createMediaRepository(db.drizzle).findById(card.id)?.path).toBe(original)
    expect(copyCandidates(db, card.id).map(row => row.path).sort()).toEqual([original, copy].sort())
    expect(fixture.sqlite.prepare('SELECT COUNT(*) AS n FROM media').get()).toEqual({n: 1})
    expect(fixture.sqlite.prepare('SELECT COUNT(*) AS n FROM verifiedMediaCopies').get()).toEqual({n: 2})
    expect(fs.existsSync(path.join(hidden, 'original.mp4'))).toBe(true)
    expect(fs.existsSync(path.join(hidden, 'Copies', 'renamed.mp4'))).toBe(true)
  })

  it('finds the same copies when a missing volume returns, including at a new path', async () => {
    const {card} = await seedLibrary()
    const hidden = path.join(workspace, 'unplugged')
    fs.renameSync(mount, hidden)
    currentMount = null
    await reconcileLocalVolumes(db, runtime())

    const returned = path.join(workspace, 'mount-returned')
    fs.renameSync(hidden, returned)
    currentMount = returned
    const result = await reconcileLocalVolumes(db, runtime())
    expect(result.remapped).toEqual([{id: volumeId, from: mount, to: returned}])

    const restoredOriginal = path.join(returned, 'original.mp4')
    const restoredCopy = path.join(returned, 'Copies', 'renamed.mp4')
    expect(createMediaRepository(db.drizzle).findById(card.id)?.path).toBe(restoredOriginal)
    expect(copyCandidates(db, card.id).map(row => row.path).sort()).toEqual([restoredOriginal, restoredCopy].sort())
    expect(fs.existsSync(restoredOriginal) && fs.existsSync(restoredCopy)).toBe(true)

    rememberCopyDiscoveryRoot(db, {key: path.join(returned, 'Copies')}, 'manual')
    let time = 100_000
    const discovery = createCopyDiscoveryService(db, {volumes: runtime()})
    services.push(discovery)
    const worker = createCopyDiscoveryAutomation(db, discovery, {
      now: () => time,
      volumes: runtime(),
      probe: async key => fs.existsSync(key) ? {identity: `${volumeId}:${key}`} : null,
    })
    workers.push(worker)
    await worker.tick()
    time += 2000
    await worker.tick()
    await discovery.tick()
    const jobs = discovery.jobs()
    expect(jobs[0]?.roots).toEqual([{key: path.join(returned, 'Copies')}])
    expect(copyCandidates(db, card.id)).toHaveLength(2)
    expect(createMediaRepository(db.drizzle).findById(card.id)?.name).toBe('Keep this title')
  })
})
