// @vitest-environment node
import {describe, expect, it} from 'vitest'
import {isExplicitlyAllowedHost, isLanHostAllowed, normalizeHostname, parseAllowedHosts} from './allowedHosts'

const none = {allowedHostsEnv: '', publicHostEnv: '', machineHostname: 'studio'}

describe('normalizeHostname', () => {
  it.each([
    ['https://Media.Example.com:443/path', 'media.example.com'],
    ['nas.local:12321', 'nas.local'],
    ['[fd00::1]:12321', 'fd00::1'],
    ['fd00::1', 'fd00::1'],
    ['example.com.', 'example.com'],
    ['', ''],
  ])('%s -> %s', (input, expected) => {
    expect(normalizeHostname(input)).toBe(expected)
  })
})

describe('isLanHostAllowed', () => {
  it.each(['192.168.1.20', '10.0.0.2', '100.101.102.103', '203.0.113.7', 'fd00::1', 'fe80::1'])(
    'accepts IP literal %s (cannot be rebound)', (host) => {
      expect(isLanHostAllowed(host, none)).toBe(true)
    },
  )

  it.each(['nas', 'mediachips', 'nas.local', 'media.lan', 'box.home.arpa', 'srv.internal', 'app.localhost'])(
    'accepts local name %s', (host) => {
      expect(isLanHostAllowed(host, none)).toBe(true)
    },
  )

  it('accepts the machine hostname and its .local form', () => {
    expect(isLanHostAllowed('studio.corp.example', {...none, machineHostname: 'studio.corp.example'})).toBe(true)
    expect(isLanHostAllowed('studio.local', none)).toBe(true)
  })

  it.each(['evil.example', 'rebind.attacker.com', '127.0.0.1.nip.io', 'local.evil.com'])(
    'rejects public DNS name %s', (host) => {
      expect(isLanHostAllowed(host, none)).toBe(false)
    },
  )

  it('accepts names from MEDIA_CHIPS_ALLOWED_HOSTS, including wildcards', () => {
    const options = {...none, allowedHostsEnv: 'media.example.com, *.home.example.org'}
    expect(isLanHostAllowed('media.example.com', options)).toBe(true)
    expect(isLanHostAllowed('tv.home.example.org', options)).toBe(true)
    expect(isLanHostAllowed('home.example.org', options)).toBe(false)
    expect(isLanHostAllowed('other.example.com', options)).toBe(false)
  })

  it('accepts MEDIA_CHIPS_PUBLIC_HOST given as a URL', () => {
    expect(isLanHostAllowed('nas.example.net', {...none, publicHostEnv: 'https://nas.example.net:8443/'})).toBe(true)
  })

  it('ignores "*" so the DNS-rebinding guard stays on', () => {
    expect(isLanHostAllowed('anything.example', {...none, allowedHostsEnv: '*'})).toBe(false)
    expect(parseAllowedHosts('*')).toEqual([])
  })

  it('rejects an empty host', () => {
    expect(isLanHostAllowed('', none)).toBe(false)
  })
})

describe('isExplicitlyAllowedHost', () => {
  it('trusts only configured names, never the "*" wildcard', () => {
    expect(isExplicitlyAllowedHost('media.example.com', {...none, allowedHostsEnv: 'media.example.com'})).toBe(true)
    expect(isExplicitlyAllowedHost('evil.example', {...none, allowedHostsEnv: '*'})).toBe(false)
    expect(isExplicitlyAllowedHost('nas.local', none)).toBe(false)
  })
})

describe('parseAllowedHosts', () => {
  it('splits on commas and whitespace and normalizes entries', () => {
    expect(parseAllowedHosts(' Media.Example.com:443 , *.Home.Org\nhttps://x.dev/ ')).toEqual([
      'media.example.com', '*.home.org', 'x.dev',
    ])
  })
})
