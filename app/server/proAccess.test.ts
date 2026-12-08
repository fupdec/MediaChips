import {afterEach, expect, it} from 'vitest'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import type {ServerConfig} from '../types/server'
import {canUseProFeature, configureProAccess} from '../../api/services/proAccess'
import {isRegisteredLicense, initializeProAccess} from './proAccess'

it('requires an unexpired license for this server device', () => {
  const now = Date.UTC(2026, 11, 4)
  const license = JSON.stringify({license_expiry: '2099-01-01', fingerprint_1: 'server'})
  expect(isRegisteredLicense(license, 'server', now)).toBe(true)
  expect(isRegisteredLicense(license, 'other', now)).toBe(false)
  expect(isRegisteredLicense(license, '', now)).toBe(false)
  expect(isRegisteredLicense('{', 'server', now)).toBe(false)
  expect(isRegisteredLicense(JSON.stringify({license_expiry: '2026-12-03', fingerprint_1: 'server'}), 'server', now)).toBe(false)
})

let temporary: string | undefined
afterEach(() => {
  if (temporary) fs.rmSync(temporary, {recursive: true, force: true})
  temporary = undefined
  configureProAccess(() => ({registered: false, settled: false, grandfathered: false}))
})

it('settles trial state on the server and ignores later client attempts to grant permanent access', () => {
  temporary = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-pro-access-'))
  const config: ServerConfig = {port: 12321, databases: []}
  initializeProAccess(config, path.join(temporary, 'config.json'), 0)
  expect(config.proAccessSettled).toBe('1')
  expect(config.proFeaturesGrandfathered).toBe('0')
  expect(canUseProFeature('faces')).toBe(true)
  config.proFeaturesGrandfathered = '1'
  config.proTrialStartedAt = '2099-01-01T00:00:00Z'
  expect(canUseProFeature('faces')).toBe(true)
  expect(config.proFeaturesGrandfathered).toBe('0')
  expect(config.proTrialStartedAt).not.toBe('2099-01-01T00:00:00Z')
})

it('skips the media COUNT getter when Pro access is already settled', () => {
  temporary = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-pro-access-settled-'))
  const config: ServerConfig = {
    port: 12321,
    databases: [],
    proAccessSettled: '1',
    proFeaturesGrandfathered: '1',
  }
  let countReads = 0
  initializeProAccess(config, path.join(temporary, 'config.json'), () => {
    countReads += 1
    return 99
  })
  expect(countReads).toBe(0)
  expect(canUseProFeature('faces')).toBe(true)
})

it('accepts lifetime licenses only on their registered device', () => {
  const license = JSON.stringify({license_expiry: '0000-00-00', fingerprint_1: 'server'})
  expect(isRegisteredLicense(license, 'server')).toBe(true)
  expect(isRegisteredLicense(license, 'other')).toBe(false)
  expect(isRegisteredLicense(license, '')).toBe(false)
})
