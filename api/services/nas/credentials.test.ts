import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import {afterEach, describe, expect, it, vi} from 'vitest'
import {createNasCredentialStore} from './credentials'

const dirs: string[] = []
afterEach(() => {
  vi.unstubAllEnvs()
  for (const dir of dirs.splice(0)) fs.rmSync(dir, {recursive: true, force: true})
})
const temp = () => { const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-nas-secrets-')); dirs.push(dir); return dir }
const id = '0f8e2b39-1111-4222-8333-944445555666'

describe('NAS credential store', () => {
  it.skipIf(process.platform === 'win32')('restricts existing vault and key permissions', () => {
    vi.stubEnv('MEDIA_CHIPS_NAS_SECRET_KEY', '')
    const dir = temp()
    const store = createNasCredentialStore(dir)
    store.set(id, {password: 'test'})
    const key = path.join(dir, 'master.key')
    fs.chmodSync(dir, 0o755)
    fs.chmodSync(key, 0o644)
    expect(store.get(id).password).toBe('test')
    expect(fs.statSync(dir).mode & 0o777).toBe(0o700)
    expect(fs.statSync(key).mode & 0o777).toBe(0o600)
  })

  it('replaces a key file cut short before any credential used it', () => {
    vi.stubEnv('MEDIA_CHIPS_NAS_SECRET_KEY', '')
    const dir = temp()
    fs.writeFileSync(path.join(dir, 'master.key'), Buffer.alloc(5))
    const store = createNasCredentialStore(dir)
    store.set(id, {password: 'secret'})
    expect(fs.statSync(path.join(dir, 'master.key')).size).toBe(32)
    expect(createNasCredentialStore(dir).get(id)).toEqual({password: 'secret'})
    expect(fs.readdirSync(dir).sort()).toEqual([`${id}.enc`, 'master.key'])
  })

  it('never replaces a damaged key once credentials depend on it', () => {
    vi.stubEnv('MEDIA_CHIPS_NAS_SECRET_KEY', '')
    const dir = temp()
    fs.writeFileSync(path.join(dir, 'master.key'), Buffer.alloc(5))
    fs.writeFileSync(path.join(dir, `${id}.enc`), 'encrypted')
    expect(() => createNasCredentialStore(dir).set(id, {password: 'secret'})).toThrow()
    expect(fs.statSync(path.join(dir, 'master.key')).size).toBe(5)
  })
})
