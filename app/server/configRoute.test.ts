import {afterEach, describe, expect, it, vi} from 'vitest'
import {createServer} from 'node:http'
import os from 'node:os'
import path from 'node:path'
import {createExpressApp} from './createApp'
import {registerConfigRoute} from './configRoute'
import {createAuthMiddleware} from './auth'
import {initLanAccess} from './lanAccess'
import type {ServerConfig} from '../types/server'

type TestServer = {
  baseUrl: string
  close: () => Promise<void>
}

async function startServer(authRequired = false, authenticated = false): Promise<TestServer> {
  const {app} = createExpressApp()
  const authService = {
    isAuthRequired: async () => authRequired,
    isRequestAuthenticated: () => authenticated,
  } as unknown as Parameters<typeof createAuthMiddleware>[0]
  if (authRequired) {
    app.use(createAuthMiddleware(authService))
  }

  registerConfigRoute(app, {
    port: 12321,
    databases: [{id: 'db1', name: 'Main', active: true}],
    ips: ['192.168.0.177'],
    hostname: 'mediachips-pc',
    tpdbApiKey: 'tpdb-secret',
    registration: '{"license_code":"ABC"}',
  } satisfies ServerConfig, path.join(os.tmpdir(), 'mediachips-config-route'), authService)

  const server = createServer(app)
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve))
  const address = server.address()
  if (!address || typeof address === 'string') throw new Error('Failed to resolve test server port')

  return {
    baseUrl: 'http://127.0.0.1:' + address.port,
    close: () => new Promise<void>((resolve, reject) => {
      server.close((error) => error ? reject(error) : resolve())
    }),
  }
}

describe('GET /api/config', () => {
  let server: TestServer | null = null

  afterEach(async () => {
    await server?.close()
    server = null
  })

  it('returns boot config before heavy routes are registered', async () => {
    server = await startServer(false)
    const response = await fetch(server.baseUrl + '/api/config')
    expect(response.ok).toBe(true)
    const body = await response.json() as {port: number; databases: unknown[]}
    expect(body.port).toBe(12321)
    expect(body.databases).toHaveLength(1)
  })

  it('stays available when password protection is on', async () => {
    server = await startServer(true)
    const response = await fetch(server.baseUrl + '/api/config')
    expect(response.status).toBe(200)
    const body = await response.json() as {port: number}
    expect(body.port).toBe(12321)
  })

  it('hides API keys from clients that have not logged in', async () => {
    server = await startServer(true, false)
    const body = await (await fetch(server.baseUrl + '/api/config')).json() as {tpdbApiKey: string}
    expect(body.tpdbApiKey).toBe('')
  })

  it('hides the license and the library path until login', async () => {
    server = await startServer(true, false)
    const before = await (await fetch(server.baseUrl + '/api/config')).json()
    expect(before).toMatchObject({locked: true, registration: '', path: ''})
    await server.close()

    server = await startServer(true, true)
    const after = await (await fetch(server.baseUrl + '/api/config')).json()
    expect(after).toMatchObject({locked: false, registration: '{"license_code":"ABC"}'})
    expect(after.path).toMatch(/db1$/)
  })

  it('returns API keys after login', async () => {
    server = await startServer(true, true)
    const body = await (await fetch(server.baseUrl + '/api/config')).json() as {tpdbApiKey: string}
    expect(body.tpdbApiKey).toBe('tpdb-secret')
  })

  it.each([['1', true], ['0', false]])('reports the LAN access forced by MEDIA_CHIPS_ALLOW_LAN=%s', async (env, expected) => {
    vi.stubEnv('MEDIA_CHIPS_ALLOW_LAN', env)
    try {
      await initLanAccess({} as never, {} as never)
      server = await startServer(true, true)
      const body = await (await fetch(server.baseUrl + '/api/config')).json()
      expect(body).toMatchObject({allowLanAccess: expected, allowLanAccessEnvLocked: true})
    } finally {
      vi.unstubAllEnvs()
      await initLanAccess({} as never, {} as never, {allowLanAccess: '0'} as never)
    }
  })

  it('returns API keys when password protection is off', async () => {
    server = await startServer(false)
    const body = await (await fetch(server.baseUrl + '/api/config')).json() as {tpdbApiKey: string}
    expect(body.tpdbApiKey).toBe('tpdb-secret')
  })
})
