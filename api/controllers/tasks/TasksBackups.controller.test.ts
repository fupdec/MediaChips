import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import Database from 'better-sqlite3'
import StreamZip from 'node-stream-zip'
import {afterEach, expect, it, vi} from 'vitest'
import type {Express} from 'express'
import type {ApiDb} from '../../types/db'
import type {ApiRequest, ApiResponse} from '../../types/http'

vi.mock('../../../app/server/configFile', () => ({loadConfigFile: () => ({config: {databases: [{id: 'active'}, {id: 'other'}]}})}))
vi.mock('../../../app/server/databaseRegistry', () => ({getDatabaseManager: () => { throw new Error('Must not change the active connection') }}))
import controller from './TasksBackups.controller'
import {resolveBackupTarget} from '../../services/backupTarget'
import {listBackgroundTasks, resetBackgroundTasksForTests} from '../../services/backgroundTasks'

let root = ''
let active: Database.Database | undefined
afterEach(() => { active?.close(); active = undefined; if (root) fs.rmSync(root, {recursive: true, force: true}) })

it('creates, lists, restores and deletes backups for an inactive database without touching the active one', async () => {
  root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-backup-target-'))
  for (const id of ['active', 'other']) {
    fs.mkdirSync(path.join(root, id))
    const sqlite = new Database(path.join(root, id, 'db.sqlite'))
    sqlite.exec(`CREATE TABLE media(id INTEGER PRIMARY KEY); INSERT INTO media VALUES(${id === 'active' ? 1 : 2})`)
    sqlite.close()
  }
  active = new Database(path.join(root, 'active', 'db.sqlite'))
  const db = {path: path.join(root, 'active'), path_databases: root, config: {id: 'active'}, sqlite: active} as ApiDb
  const handlers = controller({} as Express, db)
  const req = {query: {databaseId: 'other'}, body: {}, socket: {remoteAddress: '127.0.0.1'}, headers: {host: 'localhost'}} as unknown as ApiRequest
  const res = {sendStatus: vi.fn(), send: vi.fn(), json: vi.fn(), status: vi.fn().mockReturnThis()} as unknown as ApiResponse
  await handlers.createBackup(req, res)
  expect(res.sendStatus).toHaveBeenLastCalledWith(200)
  const files = fs.readdirSync(path.join(root, 'other', 'backups'))
  expect(files).toHaveLength(1)
  expect(fs.existsSync(path.join(root, 'active', 'backups'))).toBe(false)
  handlers.getBackups(req, res)
  expect(res.send).toHaveBeenLastCalledWith([expect.objectContaining({name: files[0]})])
  const other = new Database(path.join(root, 'other', 'db.sqlite'))
  other.exec('DELETE FROM media'); other.close()
  req.body = {name: path.parse(files[0]).name}
  await handlers.restoreBackup(req, res)
  expect(res.sendStatus).toHaveBeenLastCalledWith(200)
  expect(res.status).not.toHaveBeenCalledWith(500)
  const restored = new Database(path.join(root, 'other', 'db.sqlite'))
  try { expect(restored.prepare('SELECT id FROM media').all()).toEqual([{id: 2}]) } finally { restored.close() }
  expect(active.prepare('SELECT id FROM media').all()).toEqual([{id: 1}])
  expect(db.config?.id).toBe('active')
  expect(() => resolveBackupTarget(db, '../other')).toThrow('Database not found')
  const exported = path.join(root, 'exported')
  fs.mkdirSync(exported)
  req.body = {archive: path.parse(files[0]).name, path: exported}
  await handlers.exportBackup(req, res)
  expect(fs.existsSync(path.join(exported, files[0]))).toBe(true)
  fs.renameSync(path.join(exported, files[0]), path.join(exported, 'imported.zip'))
  req.body = {path: path.join(exported, 'imported.zip')}
  await handlers.importBackup(req, res)
  expect(fs.existsSync(path.join(root, 'other', 'backups', 'imported.zip'))).toBe(true)
  fs.unlinkSync(path.join(root, 'other', 'backups', 'imported.zip'))
  req.body = {name: path.parse(files[0]).name}
  handlers.deleteBackup(req, res)
  await vi.waitFor(() => expect(fs.readdirSync(path.join(root, 'other', 'backups'))).toEqual([]))
})

it('lists a running backup as a background task until the archive is written, and refuses a second one', async () => {
  resetBackgroundTasksForTests()
  root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-backup-task-'))
  fs.mkdirSync(path.join(root, 'active'))
  active = new Database(path.join(root, 'active', 'db.sqlite'))
  active.exec('CREATE TABLE media(id INTEGER PRIMARY KEY); INSERT INTO media VALUES(1)')
  const db = {path: path.join(root, 'active'), path_databases: root, config: {id: 'active'}, sqlite: active} as ApiDb
  const handlers = controller({} as Express, db)
  const res = () => ({sendStatus: vi.fn(), send: vi.fn(), json: vi.fn(), status: vi.fn().mockReturnThis()}) as unknown as ApiResponse
  const req = {query: {databaseId: 'active'}, body: {}, socket: {remoteAddress: '127.0.0.1'}, headers: {host: 'localhost'}} as unknown as ApiRequest

  const first = handlers.createBackup(req, res())
  expect(listBackgroundTasks()).toEqual([expect.objectContaining({id: 'libraryBackup:active', kind: 'libraryBackup'})])
  const second = res()
  await handlers.createBackup(req, second)
  expect(second.status).toHaveBeenCalledWith(409)
  await first
  expect(listBackgroundTasks()).toEqual([])
  expect(fs.readdirSync(path.join(root, 'active', 'backups'))).toHaveLength(1)
  resetBackgroundTasksForTests()
})

it.each(['active', 'other'])('creates and restores a database-only backup of %s while keeping current assets', async (id) => {
  root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-backup-db-only-'))
  for (const name of ['active', 'other']) {
    fs.mkdirSync(path.join(root, name, 'media'), {recursive: true})
    fs.mkdirSync(path.join(root, name, 'meta'), {recursive: true})
    fs.writeFileSync(path.join(root, name, 'media', 'clip'), 'media')
    fs.writeFileSync(path.join(root, name, 'meta', 'image'), 'image')
    const sqlite = new Database(path.join(root, name, 'db.sqlite'))
    sqlite.exec('CREATE TABLE media(id INTEGER PRIMARY KEY); INSERT INTO media VALUES(1)')
    sqlite.close()
  }
  // Use an inactive target for restoration: the active connection is not available in this test.
  active = new Database(path.join(root, 'active', 'db.sqlite'))
  const db = {path: path.join(root, 'active'), path_databases: root, config: {id: 'active'}, sqlite: active} as ApiDb
  const handlers = controller({} as Express, db)
  const req = {query: {databaseId: id, databaseOnly: 'true'}, body: {}, socket: {remoteAddress: '127.0.0.1'}, headers: {host: 'localhost'}} as unknown as ApiRequest
  const res = {sendStatus: vi.fn(), send: vi.fn(), json: vi.fn(), status: vi.fn().mockReturnThis()} as unknown as ApiResponse

  await handlers.createBackup(req, res)
  expect(res.sendStatus).toHaveBeenLastCalledWith(200)
  const directory = path.join(root, id, 'backups')
  const [file] = fs.readdirSync(directory)
  const zip = new StreamZip.async({file: path.join(directory, file)})
  try { expect(Object.keys(await zip.entries())).toEqual(['db.sqlite']) } finally { await zip.close() }

  req.query = {databaseId: id}
  await handlers.createBackup(req, res)
  const full = fs.readdirSync(directory).find(name => name !== file)!
  fs.copyFileSync(path.join(directory, file), path.join(directory, 'renamed.zip'))

  handlers.getBackups(req, res)
  const calls = vi.mocked(res.send).mock.calls
  const listed = calls[calls.length - 1][0] as unknown as Array<{name: string; databaseOnly?: boolean}>
  expect(listed.find(entry => entry.name === file)?.databaseOnly).toBe(true)
  expect(listed.find(entry => entry.name === 'renamed.zip')?.databaseOnly).toBe(true)
  expect(listed.find(entry => entry.name === full)?.databaseOnly).toBeUndefined()

  req.query = {databaseId: id, databaseOnly: 'invalid'}
  await handlers.createBackup(req, res)
  expect(res.status).toHaveBeenCalledWith(400)
  expect(fs.readdirSync(directory)).toHaveLength(3)

  if (id === 'other') {
    const other = new Database(path.join(root, id, 'db.sqlite'))
    other.exec('DELETE FROM media'); other.close()
    fs.writeFileSync(path.join(root, id, 'meta', 'image'), 'newer image')
    req.query = {databaseId: id}
    req.body = {name: 'renamed'}
    await handlers.restoreBackup(req, res)
    expect(res.sendStatus).toHaveBeenLastCalledWith(200)
    const restored = new Database(path.join(root, id, 'db.sqlite'))
    try { expect(restored.prepare('SELECT id FROM media').all()).toEqual([{id: 1}]) } finally { restored.close() }
    expect(fs.readFileSync(path.join(root, id, 'meta', 'image'), 'utf8')).toBe('newer image')
    expect(fs.readFileSync(path.join(root, id, 'media', 'clip'), 'utf8')).toBe('media')
  }
})
