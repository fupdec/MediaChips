// @vitest-environment node
import fs from 'node:fs'
import type {Server} from 'node:http'
import type {AddressInfo} from 'node:net'
import os from 'node:os'
import path from 'node:path'
import express from 'express'
import {afterEach, beforeEach, expect, it} from 'vitest'
import {closeTestDb, createTestDb} from '../db/testUtils/createTestDb'
import {createMediaServerProfiles} from '../services/mediaServerProfiles'
import {installSourceProfiles} from '../services/sourceProfiles'
import type {ApiDb} from '../types/db'
import registerEmby from './Emby.routes'
import registerJellyfin from './Jellyfin.routes'
import registerPlex from './Plex.routes'

const providers = ['plex', 'jellyfin', 'emby'] as const
let fixture: ReturnType<typeof createTestDb>, home: string, server: Server, base: string

beforeEach(async () => {
  fixture = createTestDb('media-server-profiles')
  home = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-media-server-profiles-'))
  installSourceProfiles(fixture.sqlite, home, 'library')
  const db = {...fixture, path_databases: home, config: {id: 'library'}} as unknown as ApiDb
  const app = express()
  registerPlex(app, db); registerJellyfin(app, db); registerEmby(app, db)
  server = app.listen(0, '127.0.0.1')
  await new Promise(resolve => server.once('listening', resolve))
  base = `http://127.0.0.1:${(server.address() as AddressInfo).port}/api`
})
afterEach(async () => {
  await new Promise(resolve => server.close(resolve))
  closeTestDb(fixture)
  fs.rmSync(home, {recursive: true, force: true})
})

const profiles = (provider: typeof providers[number], library = 'library') =>
  createMediaServerProfiles(fixture.sqlite, home, library, provider)
const remove = (provider: string, id: string) => fetch(`${base}/${provider}/profiles/${id}`, {method: 'DELETE'})
const secretFile = (id: string) => path.join(home, '.media-server-secrets', `${id}.enc`)

it.each(providers)('deletes a saved %s server with its credential in every library', async provider => {
  profiles(provider).save('http://old', 'old-key')
  profiles(provider, 'other').save('http://old', '')
  profiles(provider).save('http://new', 'new-key')
  const old = profiles(provider).list().find(profile => profile.baseUrl === 'http://old')!
  expect(fs.existsSync(secretFile(old.id))).toBe(true)

  expect((await remove(provider, old.id)).status).toBe(200)
  expect((await remove(provider, old.id)).status).toBe(200)

  expect(fs.existsSync(secretFile(old.id))).toBe(false)
  expect(profiles(provider).credential('http://old')).toBe('')
  expect(await (await fetch(`${base}/${provider}/profiles`)).json()).toMatchObject([{baseUrl: 'http://new', selected: 1}])
  expect(fixture.sqlite.prepare('SELECT COUNT(*) FROM source_profiles.mediaServerBindings WHERE profileId = ?').pluck().get(old.id)).toBe(0)
  expect(profiles(provider).credential('http://new')).toBe('new-key')
})

it('does not delete a server of another provider and rejects malformed IDs', async () => {
  profiles('plex').save('http://plex', 'plex-key')
  const [{id}] = profiles('plex').list()
  expect((await remove('emby', id)).status).toBe(200)
  expect(profiles('plex').credential('http://plex')).toBe('plex-key')
  expect((await remove('plex', 'not-an-id')).status).toBe(400)
})

it('does not restore a deleted server when a request using its credential finishes later', () => {
  profiles('plex').save('http://plex', 'plex-key')
  const [{id}] = profiles('plex').list()
  profiles('plex').remove(id)
  profiles('plex').save('http://plex', '')
  expect(fixture.sqlite.prepare('SELECT COUNT(*) FROM source_profiles.mediaServerProfiles').pluck().get()).toBe(0)
})
