// @vitest-environment node
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../../db/testUtils/createTestDb'
import type {ApiDb} from '../../types/db'
import {nasMediaPath} from '../../../shared/remoteMedia'
import {cloudMediaPath} from '../../../shared/cloudAccounts'
import {connectionDisplayName, playbackSourceInfo} from './playbackSourceInfo'

const home = '11111111-1111-4111-8111-111111111111'
const backup = '22222222-2222-4222-8222-222222222222'
const dropbox = '33333333-3333-4333-8333-333333333333'

describe('playbackSourceInfo', () => {
  let fixture: TestDb
  let db: ApiDb
  beforeEach(() => {
    fixture = createTestDb('playback-source-info')
    db = {...fixture, path: fixture.dbPath}
    fixture.sqlite.exec(`INSERT INTO sourceConnections (id, provider, config, credentialRef, createdAt) VALUES
      ('${home}', 'nas', '{"name":" Home NAS "}', 'a', '2026-01-01'),
      ('${backup}', 'nas', '{"name":"Backup NAS"}', 'b', '2026-01-01'),
      ('${dropbox}', 'dropbox', 'not json', 'c', '2026-01-01'),
      ('google-drive', 'gdrive', '{"name":"Archive Drive"}', 'd', '2026-01-01');`)
  })
  afterEach(() => closeTestDb(fixture))

  it('names the exact connection of the played path', () => {
    expect(playbackSourceInfo(db, nasMediaPath(backup, 'a.mp4'))).toEqual({provider: 'nas', name: 'Backup NAS', offline: false})
    expect(playbackSourceInfo(db, nasMediaPath(home, 'a.mp4'), true)).toEqual({provider: 'nas', name: 'Home NAS', offline: true})
    expect(playbackSourceInfo(db, 'gdrive://drive-file')).toEqual({provider: 'gdrive', name: 'Archive Drive', offline: false})
  })

  it('falls back to no name for local files, broken configs and unknown connections', () => {
    expect(playbackSourceInfo(db, '/Users/me/a.mp4')).toEqual({provider: 'local', name: null, offline: false})
    expect(playbackSourceInfo(db, cloudMediaPath('dropbox', dropbox, 'id:abc'))).toEqual({provider: 'dropbox', name: null, offline: false})
    expect(connectionDisplayName(db, '44444444-4444-4444-8444-444444444444')).toBeNull()
  })
})
