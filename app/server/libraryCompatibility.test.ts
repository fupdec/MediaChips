// @vitest-environment node
import express from 'express'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import Database from 'better-sqlite3'
import {afterEach, expect, it} from 'vitest'
import type {AddressInfo} from 'node:net'
import {libraryMaintenanceMiddleware} from './libraryMaintenance'
import {bootstrapDatabase} from '../../api/db/migrationRunner'
import {
  clearLibraryBlock,
  getLibraryBlock,
  isLibraryBlocked,
  LIBRARY_SCHEMA_NEWER_CODE,
  recordLibraryBootstrapFailure,
} from '../../api/services/libraryCompatibility'

afterEach(() => clearLibraryBlock())

async function withServer(run: (url: string, counters: {deletes: number}) => Promise<void>) {
  const app = express()
  app.use(libraryMaintenanceMiddleware)
  const counters = {deletes: 0}
  app.get('/api/ping', (_req, res) => res.sendStatus(200))
  app.get('/api/config', (_req, res) => res.json({libraryBlock: getLibraryBlock()}))
  app.post('/api/switch-database', (_req, res) => res.sendStatus(200))
  app.post('/api/TasksBackups/restoreBackup', (_req, res) => res.sendStatus(200))
  app.post('/api/Media/ids', (_req, res) => res.json({ids: [1, 2, 3]}))
  app.post('/api/Media/deleteJob/start', (_req, res) => { counters.deletes++; res.sendStatus(200) })
  const server = app.listen(0, '127.0.0.1')
  await new Promise<void>((resolve, reject) => { server.once('listening', resolve); server.once('error', reject) })
  try {
    await run(`http://127.0.0.1:${(server.address() as AddressInfo).port}`, counters)
  } finally { await new Promise<void>(resolve => server.close(() => resolve())) }
}

// Regression: an older build opened a library written by a newer one, logged the schema error and
// kept serving the API; a "select all" + delete then trashed thousands of the wrong videos.
it('blocks the library API when the schema is newer than the app', async () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-newer-schema-'))
  const file = path.join(root, 'db.sqlite')
  const db = new Database(file)
  db.exec("CREATE TABLE __drizzle_migrations(hash TEXT, created_at NUMERIC); INSERT INTO __drizzle_migrations VALUES('future',9999999999999)")
  db.close()
  try {
    const error = await bootstrapDatabase(file).then(() => null, (err: unknown) => err)
    expect(recordLibraryBootstrapFailure(error, 'lib-1')).toBe(true)
  } finally { fs.rmSync(root, {recursive: true, force: true}) }

  expect(isLibraryBlocked()).toBe(true)
  await withServer(async (url, counters) => {
    const list = await fetch(`${url}/api/Media/ids`, {method: 'POST'})
    expect(list.status).toBe(503)
    expect(await list.json()).toMatchObject({code: LIBRARY_SCHEMA_NEWER_CODE})
    expect((await fetch(`${url}/api/Media/deleteJob/start`, {method: 'POST'})).status).toBe(503)
    expect(counters.deletes).toBe(0)

    // The way out stays open.
    expect((await fetch(`${url}/api/ping`)).status).toBe(200)
    const config = await (await fetch(`${url}/api/config`)).json()
    expect(config.libraryBlock).toMatchObject({code: LIBRARY_SCHEMA_NEWER_CODE, libraryId: 'lib-1'})
    expect((await fetch(`${url}/api/switch-database`, {method: 'POST'})).status).toBe(200)
    expect((await fetch(`${url}/api/TasksBackups/restoreBackup`, {method: 'POST'})).status).toBe(200)
  })

  clearLibraryBlock()
  await withServer(async (url, counters) => {
    expect((await fetch(`${url}/api/Media/deleteJob/start`, {method: 'POST'})).status).toBe(200)
    expect(counters.deletes).toBe(1)
  })
})

it('does not block on unrelated bootstrap failures', () => {
  expect(recordLibraryBootstrapFailure(new Error('disk hiccup'), 'lib-1')).toBe(false)
  expect(recordLibraryBootstrapFailure(null, 'lib-1')).toBe(false)
  expect(isLibraryBlocked()).toBe(false)
})
