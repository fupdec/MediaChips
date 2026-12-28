// @vitest-environment node
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'

const settings = new Map<string, string>()
const lan = {enabled: true}

vi.mock('../../api/db/repositories/settings', () => ({
  createSettingsRepository: () => ({
    findAll: () => [...settings.entries()].map(([option, value]) => ({option, value})),
    upsertByOption: (option: string, value: string) => {
      settings.set(option, value)
    },
  }),
}))

vi.mock('./lanAccess', () => ({
  isLanAccessEnabled: () => lan.enabled,
}))

import {createAuthService} from './auth'

const db = {drizzle: {}} as never

beforeEach(() => {
  settings.clear()
  lan.enabled = true
})

afterEach(() => {
  settings.clear()
})

describe('first-run password setup', () => {
  it('asks a remote LAN client to create a password', async () => {
    const auth = createAuthService(db)
    const remote = {socket: {remoteAddress: '172.17.0.1'}, headers: {host: 'localhost'}} as never
    expect(await auth.needsPasswordSetup(remote)).toBe(true)
  })

  it('lets the owner at this computer skip first-run setup', async () => {
    const auth = createAuthService(db)
    const local = {socket: {remoteAddress: '127.0.0.1'}, headers: {host: 'localhost'}} as never
    expect(await auth.needsPasswordSetup(local)).toBe(false)
  })

  it('stores the first password and then refuses a second setup', async () => {
    const auth = createAuthService(db)
    expect(await auth.setInitialPassword('secret')).toBe(true)
    expect(settings.get('passwordProtection')).toBe('1')
    expect(settings.get('phrase')).toMatch(/^scrypt\$/)
    expect(await auth.isAuthRequired()).toBe(true)
    expect(await auth.verifyPassword('secret')).toBe(true)
    expect(await auth.setInitialPassword('other')).toBe(false)
  })

  it('does not set a password when LAN access is off', async () => {
    lan.enabled = false
    const auth = createAuthService(db)
    expect(await auth.setInitialPassword('secret')).toBe(false)
    expect(settings.size).toBe(0)
  })
})
