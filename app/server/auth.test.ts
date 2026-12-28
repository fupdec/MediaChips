import {afterEach, describe, expect, it, vi} from 'vitest'
import {createServer} from 'node:http'
import {createExpressApp} from './createApp'
import {allowsQuerySessionToken, createAuthMiddleware, createAuthService, createLoginThrottle, isProtectedWsPath, isSecretSettingOption, registerAuthRoutes} from './auth'

type TestServer = {
  baseUrl: string
  close: () => Promise<void>
}

async function startServer(): Promise<TestServer> {
  const {app} = createExpressApp()
  const authService = {
    isAuthRequired: async () => true,
    needsPasswordSetup: async () => false,
    isRequestAuthenticated: () => false,
  } as unknown as Parameters<typeof createAuthMiddleware>[0]
  app.use(createAuthMiddleware(authService))
  registerAuthRoutes(app, authService)
  app.get('/api/config', (_req, res) => res.json({ok: true}))
  app.get('/api/setting', (_req, res) => res.json({ok: true}))
  app.get('/api/tags', (_req, res) => res.json({ok: true}))
  app.put('/api/Setting/:option', (req, res) => res.json({updated: req.params.option}))
  app.get('/api/logs', (_req, res) => res.json({ok: true}))
  app.get('/moving/.websocket', (_req, res) => res.json({ok: true}))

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

describe('auth middleware public paths', () => {
  let server: TestServer | null = null

  afterEach(async () => {
    await server?.close()
    server = null
  })

  it('lets the SPA fetch /api/config without a session', async () => {
    server = await startServer()
    const response = await fetch(server.baseUrl + '/api/config')
    expect(response.status).toBe(200)
  })

  it('keeps public reads separate from writes', async () => {
    server = await startServer()
    expect((await fetch(server.baseUrl + '/api/setting', {method: 'POST'})).status).toBe(401)
  })

  it('limits status independently of login', async () => {
    server = await startServer()
    const url = server.baseUrl + '/api/auth/status'
    for (let i = 0; i < 120; i++) {
      const response = await fetch(url)
      expect(response.status).toBe(200)
      await response.json()
    }
    const blocked = await fetch(url)
    expect(blocked.status).toBe(429)
    expect(Number(blocked.headers.get('retry-after'))).toBeGreaterThan(0)
    expect(blocked.headers.get('cache-control')).toBe('no-store')
    expect((await fetch(server.baseUrl + '/api/auth/login', {method: 'POST'})).status).not.toBe(429)
  })

  it('still protects library routes', async () => {
    server = await startServer()
    const response = await fetch(server.baseUrl + '/api/tags')
    expect(response.status).toBe(401)
  })

  it('protects mixed-case API paths the same way as /api/', async () => {
    server = await startServer()
    const protectedPaths = [
      '/API/tags',
      '/Api/Tags',
      '/API/logs',
      '/API/Setting/tmdbApiKey',
    ]
    for (const path of protectedPaths) {
      const response = await fetch(server.baseUrl + path)
      expect(response.status, path).toBe(401)
    }

    const disablePassword = await fetch(server.baseUrl + '/API/Setting/passwordProtection', {
      method: 'PUT',
      headers: {'Content-Type': 'application/json'},
      body: JSON.stringify({value: '0'}),
    })
    expect(disablePassword.status).toBe(401)
  })

  it('still lets mixed-case public paths through without a session', async () => {
    server = await startServer()
    expect((await fetch(server.baseUrl + '/API/config')).status).toBe(200)
    expect((await fetch(server.baseUrl + '/API/setting')).status).toBe(200)
  })
})

describe('auth middleware websocket routes', () => {
  let server: TestServer | null = null

  afterEach(async () => {
    await server?.close()
    server = null
  })

  it('protects the express-ws upgrade path for /moving', async () => {
    server = await startServer()
    const response = await fetch(server.baseUrl + '/moving/.websocket')
    expect(response.status).toBe(401)
  })

  it('recognizes websocket routes with and without the express-ws suffix', () => {
    expect(isProtectedWsPath('/moving')).toBe(true)
    expect(isProtectedWsPath('/watcher/.websocket?token=x')).toBe(true)
    expect(isProtectedWsPath('/Moving/.websocket')).toBe(true)
    expect(isProtectedWsPath('/movingfoo')).toBe(false)
    expect(isProtectedWsPath('/assets/app.js')).toBe(false)
  })
})

describe('query session tokens', () => {
  it('accepts a query token only on media, download and websocket reads', () => {
    expect(allowsQuerySessionToken('/api/get-file?url=a.jpg&token=x', 'GET')).toBe(true)
    expect(allowsQuerySessionToken('/API/video/12?source=direct&token=x', 'HEAD')).toBe(true)
    expect(allowsQuerySessionToken('/api/video/12/transcode/stream?token=x', 'GET')).toBe(true)
    expect(allowsQuerySessionToken('/api/Media/3/comic/pages/0?token=x', 'GET')).toBe(true)
    expect(allowsQuerySessionToken('/api/Media/3/copies/download?copyId=a&token=x', 'GET')).toBe(true)
    expect(allowsQuerySessionToken('/api/nas/image?path=a&token=x', 'GET')).toBe(true)
    expect(allowsQuerySessionToken('/api/drive/files/abc/stream?token=x', 'GET')).toBe(true)
    expect(allowsQuerySessionToken('/moving/.websocket?token=x', 'GET')).toBe(true)
    expect(allowsQuerySessionToken('/api/tags?token=x', 'GET')).toBe(false)
    expect(allowsQuerySessionToken('/api/get-file?token=x', 'POST')).toBe(false)
    expect(allowsQuerySessionToken('/api/Setting/passwordProtection?token=x', 'PUT')).toBe(false)
  })

  it('ignores a query token on ordinary API routes', () => {
    const auth = createAuthService({} as Parameters<typeof createAuthService>[0])
    const token = auth.createSession()
    expect(auth.extractToken({
      headers: {},
      query: {token},
      url: '/api/get-file?token=' + token,
      method: 'GET',
    } as never)).toBe(token)
    expect(auth.extractToken({
      headers: {},
      query: {token},
      url: '/api/tags?token=' + token,
      method: 'GET',
    } as never)).toBeNull()
    expect(auth.extractToken({
      headers: {authorization: 'Bearer ' + token},
      query: {},
      url: '/api/tags',
      method: 'GET',
    } as never)).toBe(token)
  })

  it('rejects a media token on mutating websocket routes', () => {
    const auth = createAuthService({} as Parameters<typeof createAuthService>[0])
    const token = auth.createSession()
    const mediaToken = auth.mediaTokenFor(token)
    expect(mediaToken).toBeTruthy()
    expect(auth.isRequestAuthenticated({
      headers: {},
      query: {token: mediaToken},
      url: '/api/get-file?token=' + mediaToken,
      method: 'GET',
    } as never)).toBe(true)
    expect(auth.isRequestAuthenticated({
      headers: {},
      query: {token: mediaToken},
      url: '/moving/.websocket?token=' + mediaToken,
      method: 'GET',
    } as never)).toBe(false)
    expect(auth.isRequestAuthenticated({
      headers: {},
      query: {token},
      url: '/moving/.websocket?token=' + token,
      method: 'GET',
    } as never)).toBe(true)
  })
})

describe('login hardening', () => {
  it('locks a client out after repeated failures and unlocks after the window', () => {
    let clock = 0
    const throttle = createLoginThrottle({windowMs: 1000, maxFailures: 3, now: () => clock})
    for (let i = 0; i < 3; i += 1) throttle.recordFailure('1.2.3.4')
    expect(throttle.retryAfterMs('1.2.3.4')).toBe(1000)
    expect(throttle.retryAfterMs('5.6.7.8')).toBe(0)
    clock = 1001
    expect(throttle.retryAfterMs('1.2.3.4')).toBe(0)
  })

  it('clears failures after a successful login', () => {
    const throttle = createLoginThrottle({maxFailures: 2})
    throttle.recordFailure('a')
    throttle.reset('a')
    throttle.recordFailure('a')
    expect(throttle.retryAfterMs('a')).toBe(0)
  })
})

describe('secret settings', () => {
  it('treats the password and third-party credentials as secret', () => {
    for (const option of ['phrase', 'tmdbApiKey', 'tpdbApiKey', 'jellyfinApiKey', 'plexToken', 'clientSecret', 'registration']) {
      expect(isSecretSettingOption(option)).toBe(true)
    }
  })

  it('keeps login-screen settings readable', () => {
    for (const option of ['passwordProtection', 'passwordHint', 'theme', 'tmdbPersonMetaId']) {
      expect(isSecretSettingOption(option)).toBe(false)
    }
  })
})

describe('settings sanitizing', () => {
  const service = createAuthService({} as Parameters<typeof createAuthService>[0])
  const rows = [
    {option: 'phrase', value: 'scrypt$16384$8$1$c2FsdA==$aGFzaA=='},
    {option: 'tmdbApiKey', value: 'tmdb-key'},
    {option: 'passwordHint', value: 'pet name'},
  ]

  it('never sends the stored password hash, even after login', () => {
    const value = (authenticated: boolean, protection: boolean) => Object.fromEntries(
      service.sanitizeSettingRows(rows, protection, authenticated).map((row) => [row.option, row.value]),
    )
    expect(value(true, true)).toEqual({phrase: '', tmdbApiKey: 'tmdb-key', passwordHint: 'pet name'})
    expect(value(false, true)).toEqual({phrase: '', tmdbApiKey: '', passwordHint: 'pet name'})
    expect(value(false, false)).toEqual({phrase: '', tmdbApiKey: 'tmdb-key', passwordHint: 'pet name'})
  })
})

describe('sessions', () => {
  const service = () => createAuthService({} as Parameters<typeof createAuthService>[0])
  const withToken = (token: string) => ({headers: {authorization: `Bearer ${token}`}, query: {}}) as unknown as Parameters<ReturnType<typeof service>['revokeOtherSessions']>[0]

  it('ends every session but the one that changed the password', () => {
    const auth = service()
    const mine = auth.createSession()
    const other = auth.createSession()
    auth.revokeOtherSessions(withToken(mine))
    expect(auth.validateToken(mine)).toBe(true)
    expect(auth.validateToken(other)).toBe(false)
  })

  it('does not let a token issued without a password open a protected library', () => {
    const auth = service()
    const token = auth.createSession({passwordChecked: false})
    expect(auth.validateToken(token)).toBe(false)
    // The one who turns the password on keeps working.
    auth.revokeOtherSessions(withToken(token))
    expect(auth.validateToken(token)).toBe(true)
  })

  it('ends all sessions when the change came without one', () => {
    const auth = service()
    const token = auth.createSession()
    auth.revokeOtherSessions(withToken('unknown'))
    expect(auth.validateToken(token)).toBe(false)
    expect(auth.validateToken('unknown')).toBe(false)
  })

  it('notifies once per revoked session on logout and exact expiry', () => {
    const auth = service()
    const listener = vi.fn()
    auth.onSessionsRevoked(listener)
    const token = auth.createSession()
    auth.revokeToken(token)
    auth.revokeToken(token)
    expect(listener).toHaveBeenCalledTimes(1)
    const clock = vi.spyOn(Date, 'now').mockReturnValue(0)
    try {
      const other = auth.createSession()
      clock.mockReturnValue(12 * 60 * 60 * 1000)
      expect(auth.validateToken(other)).toBe(false)
      expect(listener).toHaveBeenCalledTimes(2)
    } finally {
      clock.mockRestore()
    }
  })

  it('tells open sockets when sessions end', () => {
    const auth = service()
    const listener = vi.fn()
    const stop = auth.onSessionsRevoked(listener)
    auth.revokeOtherSessions(withToken('any'))
    expect(listener).toHaveBeenCalledTimes(1)
    stop()
    auth.revokeOtherSessions(withToken('any'))
    expect(listener).toHaveBeenCalledTimes(1)
  })
})

describe('login limit', () => {
  it('counts parallel attempts that are still being checked', async () => {
    let login: ((req: unknown, res: unknown) => Promise<unknown>) | undefined
    const app = {
      get: () => {},
      post: (route: string, ...handlers: unknown[]) => {
        if (route === '/api/auth/login') login = handlers[handlers.length - 1] as typeof login
      },
    }
    const verifyPassword = vi.fn(async () => {
      await new Promise((resolve) => setTimeout(resolve, 5))
      return false
    })
    registerAuthRoutes(
      app as never,
      {isAuthRequired: async () => true, verifyPassword} as never,
      createLoginThrottle({maxFailures: 3}),
    )
    const statuses = await Promise.all(Array.from({length: 10}, async () => {
      let code = 200
      const res = {setHeader: () => {}, json: () => res, status: (value: number) => { code = value; return res }}
      await login!({body: {password: 'guess'}, ip: '10.0.0.5', headers: {}}, res)
      return code
    }))
    expect(verifyPassword).toHaveBeenCalledTimes(3)
    expect(statuses.filter((code) => code === 429)).toHaveLength(7)
  })
})
