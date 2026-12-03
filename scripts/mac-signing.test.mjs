import {mkdirSync, mkdtempSync, rmSync, writeFileSync} from 'fs'
import {tmpdir} from 'os'
import {join} from 'path'
import {afterEach, describe, expect, it} from 'vitest'
import {
  applyMacDeveloperIdSigning,
  hasAppleNotarizeCredentials,
  wantsMacDeveloperIdSign,
  withLocalMacSigningEnv,
} from './mac-signing.mjs'

const tempRoots = []
afterEach(() => {
  for (const dir of tempRoots.splice(0)) rmSync(dir, {recursive: true, force: true})
})

function rootWithSigningFile(content) {
  const root = mkdtempSync(join(tmpdir(), 'mc-mac-sign-'))
  tempRoots.push(root)
  if (content !== undefined) {
    mkdirSync(join(root, 'build'))
    writeFileSync(join(root, 'build/mac-signing.env'), content)
  }
  return root
}

describe('mac-signing', () => {
  it('wantsMacDeveloperIdSign reads opt-in flags', () => {
    expect(wantsMacDeveloperIdSign({})).toBe(false)
    expect(wantsMacDeveloperIdSign({MEDIA_CHIPS_MAC_SIGN: '1'})).toBe(true)
    expect(wantsMacDeveloperIdSign({CSC_LINK: 'base64'})).toBe(true)
    expect(wantsMacDeveloperIdSign({CSC_NAME: 'Developer ID Application: Test'})).toBe(true)
  })

  it('hasAppleNotarizeCredentials accepts either auth style', () => {
    expect(hasAppleNotarizeCredentials({})).toBe(false)
    expect(hasAppleNotarizeCredentials({
      APPLE_ID: 'a@b.c',
      APPLE_APP_SPECIFIC_PASSWORD: 'x',
      APPLE_TEAM_ID: 'TEAM',
    })).toBe(true)
    expect(hasAppleNotarizeCredentials({
      APPLE_API_KEY: '/tmp/key.p8',
      APPLE_API_KEY_ID: 'KEY',
      APPLE_API_ISSUER: 'uuid',
    })).toBe(true)
  })

  it('applyMacDeveloperIdSigning drops ad-hoc identity and sets entitlements', () => {
    const next = applyMacDeveloperIdSigning({
      appId: 'com.mediachips.app',
      mac: {
        identity: '-',
        hardenedRuntime: false,
        category: 'public.app-category.utilities',
      },
    })
    expect(next.mac.identity).toBeUndefined()
    expect(next.mac.hardenedRuntime).toBe(true)
    expect(next.mac.entitlements).toBe('build/entitlements.mac.plist')
    expect(next.mac.entitlementsInherit).toBe('build/entitlements.mac.plist')
    expect(next.mac.category).toBe('public.app-category.utilities')
  })

  it('applyMacDeveloperIdSigning keeps CSC_NAME as identity', () => {
    const next = applyMacDeveloperIdSigning(
      {mac: {identity: '-'}},
      {CSC_NAME: 'Developer ID Application: Someone (ABC)'},
    )
    expect(next.mac.identity).toBe('Developer ID Application: Someone (ABC)')
  })

  it('withLocalMacSigningEnv leaves env alone without the local file', () => {
    const env = {PATH: '/bin'}
    expect(withLocalMacSigningEnv(rootWithSigningFile(), env)).toEqual({env, loaded: false})
  })

  it('withLocalMacSigningEnv fills missing values but keeps shell values', () => {
    const root = rootWithSigningFile([
      '# comment',
      'MEDIA_CHIPS_MAC_SIGN=1',
      'APPLE_API_KEY_ID=FROMFILE',
      'APPLE_API_ISSUER="issuer-uuid"',
      'CSC_NAME=Developer ID Application: File (ABC)',
    ].join('\n'))
    const {env, loaded} = withLocalMacSigningEnv(root, {APPLE_API_KEY_ID: 'FROMSHELL', CSC_NAME: ''})
    expect(loaded).toBe(true)
    expect(env.MEDIA_CHIPS_MAC_SIGN).toBe('1')
    expect(env.APPLE_API_KEY_ID).toBe('FROMSHELL')
    expect(env.APPLE_API_ISSUER).toBe('issuer-uuid')
    expect(env.CSC_NAME).toBe('Developer ID Application: File (ABC)')
  })

  it('MEDIA_CHIPS_MAC_SIGN=0 turns signing off and ignores the local file', () => {
    expect(wantsMacDeveloperIdSign({MEDIA_CHIPS_MAC_SIGN: '0', CSC_NAME: 'Someone (ABC)', CSC_LINK: 'x'})).toBe(false)
    const root = rootWithSigningFile('MEDIA_CHIPS_MAC_SIGN=1\nCSC_NAME=Someone (ABC)\n')
    const env = {MEDIA_CHIPS_MAC_SIGN: '0'}
    expect(withLocalMacSigningEnv(root, env)).toEqual({env, loaded: false})
  })
})
