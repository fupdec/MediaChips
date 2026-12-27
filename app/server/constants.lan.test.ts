// @vitest-environment node
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import type {Request, Response} from 'express'
import {createCorsMiddleware, isAllowedHostHeader, isAllowedOrigin} from './constants'

const lan = vi.hoisted(() => ({enabled: true}))
vi.mock('./lanAccess', () => ({
  isLanAccessEnabled: () => lan.enabled,
  getBindHost: () => (lan.enabled ? '0.0.0.0' : '127.0.0.1'),
}))


function run(headers: Record<string, string>, method = 'GET') {
  const res = {header: vi.fn(), sendStatus: vi.fn(), status: vi.fn().mockReturnThis(), json: vi.fn()} as unknown as Response
  const next = vi.fn()
  createCorsMiddleware()({method, headers} as Request, res, next)
  return {res, next}
}

describe('CORS / Host guard with LAN access on', () => {
  beforeEach(() => {
    lan.enabled = true
    vi.stubEnv('MEDIA_CHIPS_ALLOWED_HOSTS', '')
    vi.stubEnv('MEDIA_CHIPS_PUBLIC_HOST', '')
  })
  afterEach(() => {
    vi.unstubAllEnvs()
  })

  it('rejects a DNS-rebound public Host even without an Origin header', () => {
    const {res, next} = run({host: 'rebind.attacker.example:12321'})
    expect(res.status).toHaveBeenCalledWith(403)
    expect(next).not.toHaveBeenCalled()
  })

  it.each(['192.168.1.20:12321', 'nas.local:12321', 'nas:12321', '[fd00::5]:12321', 'localhost:12321'])(
    'accepts LAN Host %s', (host) => {
      expect(run({host}).next).toHaveBeenCalled()
    },
  )

  it('accepts a reverse-proxy domain listed in MEDIA_CHIPS_ALLOWED_HOSTS, with its own Origin', () => {
    vi.stubEnv('MEDIA_CHIPS_ALLOWED_HOSTS', 'media.example.com')
    const {next} = run({host: 'media.example.com', origin: 'https://media.example.com'}, 'POST')
    expect(next).toHaveBeenCalled()
  })

  it('accepts a same-origin page opened by a local name', () => {
    expect(isAllowedOrigin('http://nas.local:12321', 'nas.local:12321')).toBe(true)
    expect(isAllowedOrigin('http://[fd00::5]:12321', '[fd00::5]:12321')).toBe(true)
  })

  it('does not treat a rebound same-origin page as trusted', () => {
    expect(isAllowedOrigin('http://rebind.attacker.example:12321', 'rebind.attacker.example:12321')).toBe(false)
  })

  it.each(['http://192.168.1.21:12321', 'http://10.example.org', 'http://nas.local:3000'])(
    'rejects unrelated LAN origin %s', origin => {
      expect(isAllowedOrigin(origin, 'nas.local:12321')).toBe(false)
    },
  )

  it.each(['[::1]extra', 'localhost:bad', 'nas:65536'])('rejects malformed Host %s', host => {
    expect(isAllowedHostHeader(host)).toBe(false)
  })

  it('rejects a foreign Origin aimed at a LAN Host', () => {
    const {res, next} = run({host: '192.168.1.20:12321', origin: 'https://evil.example'}, 'POST')
    expect(res.status).toHaveBeenCalledWith(403)
    expect(next).not.toHaveBeenCalled()
  })
})

describe('CORS / Host guard with LAN access off', () => {
  beforeEach(() => {
    lan.enabled = false
  })

  it('keeps accepting only loopback hosts', () => {
    expect(isAllowedHostHeader('127.0.0.1:12321')).toBe(true)
    expect(isAllowedHostHeader('192.168.1.20:12321')).toBe(false)
    expect(isAllowedHostHeader('nas.local:12321')).toBe(false)
  })

  it('ignores same-origin and allow-listed names for origins', () => {
    vi.stubEnv('MEDIA_CHIPS_ALLOWED_HOSTS', 'media.example.com')
    expect(isAllowedOrigin('https://media.example.com', 'media.example.com')).toBe(false)
    vi.unstubAllEnvs()
  })
})
