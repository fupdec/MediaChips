import type { ApiDb } from '../../api/types/db'
import type { Express, Request, Response, NextFunction } from 'express'
import crypto from 'crypto'
import { createSettingsRepository } from '../../api/db/repositories/settings'
import { validateBody } from '../../api/middleware/validateBody'
import { AuthLoginRequestSchema } from '../../shared/schemas/requests'
import { hashPassword, isPasswordHash, verifyStoredPassword } from '../../api/utils/passwordHash'
import { createPasswordResetWatcher } from './passwordReset'
import { isLanAccessEnabled } from './lanAccess'
import { isLocalSetupRequest } from '../../api/utils/requestTrust'

const SESSION_TTL_MS = 12 * 60 * 60 * 1000
const SETTINGS_CACHE_MS = 10_000

interface Session {
  createdAt: number
  expiresAt: number
  mediaToken: string
  /** False when it was issued with the password off; such a session never opens a protected library. */
  passwordChecked: boolean
}

interface SecuritySettings {
  passwordProtection: boolean
  phrase: string
}

interface SettingRow {
  option: string
  value: string
}

type AuthService = ReturnType<typeof createAuthService>

/**
 * Settings that must not reach a client before it logs in: the password itself,
 * the license record and any third-party credential (tmdbApiKey, tpdbApiKey, jellyfinApiKey, …).
 * Matched by suffix so new keys are covered without touching this list.
 * Not /password/i — passwordProtection and passwordHint are needed by the login screen.
 */
function isSecretSettingOption(option: string): boolean {
  return option === 'phrase' || option === 'registration' || /(api_?key|token|secret)$/i.test(option)
}


const LOGIN_WINDOW_MS = 15 * 60 * 1000
const LOGIN_MAX_FAILURES = 10

/** Per-client failed-login counter so the password can't be brute-forced over LAN. */
function createLoginThrottle({windowMs = LOGIN_WINDOW_MS, maxFailures = LOGIN_MAX_FAILURES, now = Date.now} = {}) {
  const failures = new Map<string, {count: number; resetAt: number}>()
  let nextSweep = now() + windowMs

  function entry(key: string) {
    const current = failures.get(key)
    if (current && now() < current.resetAt) return current
    failures.delete(key)
    return null
  }

  return {
    /** Milliseconds until the client may try again, or 0 when allowed. */
    retryAfterMs(key: string): number {
      const current = entry(key)
      return current && current.count >= maxFailures ? current.resetAt - now() : 0
    },
    recordFailure(key: string) {
      const time = now()
      if (time >= nextSweep) {
        for (const [client, value] of failures) {
          if (time >= value.resetAt) failures.delete(client)
        }
        nextSweep = time + windowMs
      }
      const current = entry(key)
      if (current) current.count += 1
      else failures.set(key, {count: 1, resetAt: now() + windowMs})
    },
    reset(key: string) {
      failures.delete(key)
    },
  }
}

function clientKey(req: Request): string {
  return req.ip || req.socket?.remoteAddress || 'unknown'
}

interface AuthServiceOptions {
  /** Folder that holds app_storage; a RESET_PASSWORD file there resets the lock. */
  dataDir?: string
}

function createAuthService(db: ApiDb, options: AuthServiceOptions = {}) {
  const sessions = new Map<string, Session>()
  const mediaTokens = new Map<string, string>()
  const revokeListeners = new Set<() => void>()
  let settingsCache: { at: number; settings: SecuritySettings } | null = null

  function invalidateSettingsCache() {
    settingsCache = null
  }

  const resetWatcher = options.dataDir
    ? createPasswordResetWatcher({
        db,
        dataDir: options.dataDir,
        onReset: () => {
          invalidateSettingsCache()
          sessions.clear()
          mediaTokens.clear()
          notifyRevocation()
        },
      })
    : null

  /** Path of the file the owner creates to reset the password, when enabled. */
  const resetFlagPath = resetWatcher?.flagPath ?? null

  function applyPendingPasswordReset(force = false): boolean {
    return resetWatcher ? resetWatcher.applyPendingReset(force) : false
  }

  async function loadSecuritySettings(): Promise<SecuritySettings> {
    applyPendingPasswordReset()
    if (settingsCache && Date.now() - settingsCache.at < SETTINGS_CACHE_MS) {
      return settingsCache.settings
    }

    const rows = createSettingsRepository(db.drizzle).findAll() as SettingRow[]
    const map = Object.fromEntries(rows.map((row) => [row.option, row.value]))
    const settings = {
      passwordProtection: map.passwordProtection === '1',
      phrase: map.phrase || '',
    }

    settingsCache = {at: Date.now(), settings}
    return settings
  }

  function createSession({passwordChecked = true}: {passwordChecked?: boolean} = {}): string {
    const token = crypto.randomBytes(32).toString('hex')
    const mediaToken = crypto.randomBytes(32).toString('hex')
    const now = Date.now()
    sessions.set(token, {createdAt: now, expiresAt: now + SESSION_TTL_MS, mediaToken, passwordChecked})
    mediaTokens.set(mediaToken, token)
    return token
  }

  function mediaTokenFor(sessionToken: string): string | null {
    return sessions.get(sessionToken)?.mediaToken ?? null
  }

  function resolveSessionToken(token: string | undefined | null, {allowMedia = false} = {}): string | null {
    if (!token) return null
    if (sessions.has(token)) return token
    if (!allowMedia) return null
    return mediaTokens.get(token) ?? null
  }

  function validateToken(token: string | undefined | null, {allowMedia = false} = {}): boolean {
    const sessionToken = resolveSessionToken(token, {allowMedia})
    if (!sessionToken) return false

    const session = sessions.get(sessionToken)
    if (!session) return false

    if (Date.now() >= session.expiresAt) {
      revokeToken(sessionToken)
      return false
    }

    return session.passwordChecked
  }

  function revokeToken(token: string) {
    const sessionToken = resolveSessionToken(token, {allowMedia: true})
    if (!sessionToken) return
    const session = sessions.get(sessionToken)
    if (session) mediaTokens.delete(session.mediaToken)
    if (sessions.delete(sessionToken)) notifyRevocation()
  }

  function revokeAllSessions() {
    if (!sessions.size) return
    sessions.clear()
    mediaTokens.clear()
    notifyRevocation()
  }

  function notifyRevocation() {
    for (const listener of [...revokeListeners]) listener()
  }

  /**
   * After the password or its switch changes, everyone else has to log in again.
   * The client that made the change was allowed to make it, so it stays logged in.
   */
  function revokeOtherSessions(req: Request) {
    const token = extractToken(req)
    const current = token ? sessions.get(token) : undefined
    sessions.clear()
    mediaTokens.clear()
    if (token && current && Date.now() < current.expiresAt) {
      sessions.set(token, {...current, passwordChecked: true})
      mediaTokens.set(current.mediaToken, token)
    }
    notifyRevocation()
  }

  /** Open WebSockets passed the login check once, at connect; they have to be told. */
  function onSessionsRevoked(listener: () => void): () => void {
    revokeListeners.add(listener)
    return () => { revokeListeners.delete(listener) }
  }

  async function isAuthRequired(): Promise<boolean> {
    const settings = await loadSecuritySettings()
    return settings.passwordProtection
  }

  /** LAN/Docker first run: the library stays closed until a password exists. */
  async function needsPasswordSetup(req?: Request): Promise<boolean> {
    if (!isLanAccessEnabled()) return false
    if (req && isLocalSetupRequest(req)) return false
    const settings = await loadSecuritySettings()
    return !settings.passwordProtection || !settings.phrase
  }

  async function setInitialPassword(password: string): Promise<boolean> {
    if (!password) return false
    if (!isLanAccessEnabled()) return false
    const settings = await loadSecuritySettings()
    if (settings.passwordProtection && settings.phrase) return false
    const repo = createSettingsRepository(db.drizzle)
    repo.upsertByOption('phrase', await hashPassword(password))
    repo.upsertByOption('passwordProtection', '1')
    invalidateSettingsCache()
    return true
  }

  async function verifyPassword(password: string): Promise<boolean> {
    const settings = await loadSecuritySettings()
    if (!settings.passwordProtection) return true

    if (!settings.phrase) return false

    const valid = await verifyStoredPassword(password, settings.phrase)
    // Installs from before hashing stored the phrase in plain text; upgrade it
    // the first time the owner logs in with it.
    if (valid && settings.phrase && !isPasswordHash(settings.phrase)) {
      try {
        createSettingsRepository(db.drizzle).upsertByOption('phrase', await hashPassword(password))
        invalidateSettingsCache()
      } catch (error) {
        console.warn('Failed to upgrade stored password hash:', error)
      }
    }
    return valid
  }

  function extractToken(req: Request): string | null {
    const authHeader = req.headers.authorization
    if (typeof authHeader === 'string' && authHeader.startsWith('Bearer ')) {
      return authHeader.slice(7).trim()
    }

    if (!allowsQuerySessionToken(req.url || '', req.method || 'GET')) return null

    const queryToken = req.query?.token
    if (typeof queryToken === 'string' && queryToken.trim()) {
      return queryToken.trim()
    }
    if (Array.isArray(queryToken) && typeof queryToken[0] === 'string' && queryToken[0].trim()) {
      return queryToken[0].trim()
    }

    return null
  }

  function isRequestAuthenticated(req: Request): boolean {
    const token = extractToken(req)
    const allowMedia = allowsMediaQueryToken(req.url || '', req.method || 'GET')
      && !(typeof req.headers.authorization === 'string' && req.headers.authorization.startsWith('Bearer '))
    return validateToken(token, {allowMedia})
  }

  function sanitizeRow(row: SettingRow, passwordProtection: boolean, authenticated: boolean): SettingRow {
    // The stored password is a hash — useless to any client, so never sent.
    if (row.option === 'phrase') return {...row, value: ''}
    if (!passwordProtection || authenticated) return row
    return isSecretSettingOption(row.option) ? {...row, value: ''} : row
  }

  function sanitizeSettingRows(
    rows: SettingRow[],
    passwordProtection: boolean,
    authenticated: boolean,
  ): SettingRow[] {
    return rows.map((row) => sanitizeRow(row, passwordProtection, authenticated))
  }

  function sanitizeSettingRow(
    row: SettingRow | null,
    passwordProtection: boolean,
    authenticated: boolean,
  ): SettingRow | null {
    if (!row) return row
    return sanitizeRow(row, passwordProtection, authenticated)
  }

  setInterval(() => {
    const now = Date.now()
    const before = sessions.size
    for (const [token, session] of sessions) {
      if (now >= session.expiresAt) {
        const mediaToken = session.mediaToken
        sessions.delete(token)
        mediaTokens.delete(mediaToken)
      }
    }
    if (sessions.size !== before) notifyRevocation()
  }, 60 * 60 * 1000).unref()

  return {
    invalidateSettingsCache,
    applyPendingPasswordReset,
    resetFlagPath,
    loadSecuritySettings,
    createSession,
    mediaTokenFor,
    validateToken,
    revokeToken,
    revokeAllSessions,
    revokeOtherSessions,
    onSessionsRevoked,
    isAuthRequired,
    needsPasswordSetup,
    setInitialPassword,
    verifyPassword,
    extractToken,
    isRequestAuthenticated,
    sanitizeSettingRows,
    sanitizeSettingRow,
  }
}

const PUBLIC_READ_PATHS = new Set([
  '/api/health',
  '/api/ping',
  '/api/config',
  '/api/clear-cache',
  '/api/auth/status',
  '/api/setting',
  // Google OAuth redirect lands here without a MediaChips session cookie.
  '/api/drive/oauth/callback',
  '/api/cloud-accounts/oauth/callback',
])

/** Pathname only, lower-cased: Express matches routes case-insensitively. */
function requestPathname(url: string): string {
  return url.split('?')[0].toLowerCase()
}

function isPublicApiPath(url: string, method: string): boolean {
  const path = requestPathname(url)
  if (method === 'POST') {
    return path === '/api/auth/login' || path === '/api/auth/logout' || path === '/api/auth/setup'
  }
  return (method === 'GET' || method === 'HEAD') && PUBLIC_READ_PATHS.has(path)
}

// WebSocket routes live outside /api/ but can move/rename files on disk, so they
// must pass the same session check. express-ws rewrites the upgrade URL to
// `/<route>/.websocket` before it reaches the middleware stack.
const PROTECTED_WS_PATHS = ['/moving', '/watcher']

function isProtectedWsPath(url: string): boolean {
  const path = requestPathname(url)
  return PROTECTED_WS_PATHS.some((wsPath) => path === wsPath || path.startsWith(wsPath + '/'))
}

/**
 * `<img>`, `<video>` and download links cannot send Authorization, so those GETs
 * still carry the session in the query. Every other route must use the header:
 * a token in a library JSON URL would leak through logs, history and Referer.
 */
const QUERY_TOKEN_GET_PATH = new RegExp([
  '^/api/get-file$',
  '^/api/video/\\d+(?:/transcode/stream)?$',
  '^/api/media/\\d+/comic/pages/\\d+$',
  '^/api/media/\\d+/copies/(?:download|stream)$',
  '^/api/cloud-accounts/(?:[^/]+/stream|media/\\d+/stream)$',
  '^/api/drive/files/[^/]+/stream$',
  '^/api/nas/(?:image|connections/[^/]+/stream|media/\\d+/stream)$',
  '^/api/web-video/\\d+/stream$',
  '^/api/source-catalog/media/\\d+/offline/stream$',
  '^/api/remote-processing/jobs/[^/]+/result$',
].join('|'))

function allowsQuerySessionToken(url: string, method: string): boolean {
  if (isProtectedWsPath(url)) return true
  if (method !== 'GET' && method !== 'HEAD') return false
  return QUERY_TOKEN_GET_PATH.test(requestPathname(url))
}

/** Media tokens may appear in image/video URLs; they must not open mutating sockets. */
function allowsMediaQueryToken(url: string, method: string): boolean {
  if (isProtectedWsPath(url)) return false
  return allowsQuerySessionToken(url, method)
}

function requiresAuthCheck(url: string): boolean {
  // Must ignore case: Express routing is case-insensitive, so /API/... still
  // reaches /api/... handlers. A case-sensitive prefix check skipped auth.
  return requestPathname(url).startsWith('/api/') || isProtectedWsPath(url)
}

function networkAccessNeedsPassword(req: Request): boolean {
  return isLanAccessEnabled() && !isLocalSetupRequest(req)
}

function createAuthMiddleware(authService: AuthService) {
  return async (req: Request, res: Response, next: NextFunction) => {
    const url = req.url || ''
    if (!requiresAuthCheck(url)) return next()
    if (req.method === 'OPTIONS') return next()
    if (isPublicApiPath(url, req.method)) return next()

    try {
      const required = await authService.isAuthRequired()
      if (!required && !networkAccessNeedsPassword(req)) return next()

      if (authService.isRequestAuthenticated(req)) return next()

      return res.status(401).json({
        message: required ? 'Authentication required' : 'Password required for network access',
      })
    } catch (err) {
      next(err)
    }
  }
}

function registerAuthRoutes(app: Express, authService: AuthService, throttle = createLoginThrottle()) {
  function limit(maxRequests: number) {
    const requests = createLoginThrottle({windowMs: 60_000, maxFailures: maxRequests})
    return (req: Request, res: Response, next: NextFunction) => {
      res.setHeader('Cache-Control', 'no-store')
      const key = clientKey(req)
      const wait = requests.retryAfterMs(key)
      if (wait > 0) {
        res.setHeader('Retry-After', String(Math.ceil(wait / 1000)))
        return res.status(429).json({message: 'Too many requests'})
      }
      requests.recordFailure(key)
      next()
    }
  }

  app.get('/api/auth/status', limit(120), async (req: Request, res: Response) => {
    try {
      const passwordRequired = await authService.isAuthRequired()
      const setupRequired = await authService.needsPasswordSetup(req)
      const required = passwordRequired || setupRequired || networkAccessNeedsPassword(req)
      res.json({
        required,
        authenticated: authService.isRequestAuthenticated(req),
        ...(setupRequired ? {setupRequired: true} : {}),
        // Shown on the lock screen so the owner knows where to put the flag file.
        ...(passwordRequired && isLocalSetupRequest(req) && authService.resetFlagPath
          ? {resetPath: authService.resetFlagPath}
          : {}),
      })
    } catch (_err: unknown) {
      res.status(500).json({message: 'Failed to read auth status'})
    }
  })

  app.post('/api/auth/setup', limit(10), validateBody(AuthLoginRequestSchema), async (req: Request, res: Response) => {
    try {
      const password = req.body?.password
      if (typeof password !== 'string' || !password.trim()) {
        return res.status(400).json({message: 'Password required'})
      }
      const saved = await authService.setInitialPassword(password.trim())
      if (!saved) {
        return res.status(409).json({message: 'Password is already set'})
      }
      const token = authService.createSession()
      res.json({token, mediaToken: authService.mediaTokenFor(token), required: true})
    } catch (_err: unknown) {
      res.status(500).json({message: 'Failed to set password'})
    }
  })

  app.post('/api/auth/login', limit(30), validateBody(AuthLoginRequestSchema), async (req: Request, res: Response) => {
    try {
      const required = await authService.isAuthRequired()
      const password = req.body?.password
      const localSetup = isLocalSetupRequest(req)

      if (!required && !networkAccessNeedsPassword(req)) {
        const token = authService.createSession({passwordChecked: false})
        return res.json({token, mediaToken: authService.mediaTokenFor(token), required: false})
      }

      if (!required) {
        return res.status(403).json({message: 'Password protection must be enabled for network access'})
      }

      if (typeof password !== 'string') {
        return res.status(400).json({message: 'Password required'})
      }

      // Local first-run: protection can be switched on before a phrase exists.
      // Remote clients never get that empty-password session.
      if (password === '' && localSetup) {
        const settings = await authService.loadSecuritySettings()
        if (!settings.phrase) {
          const token = authService.createSession()
          return res.json({token, mediaToken: authService.mediaTokenFor(token), required: true})
        }
      }

      const key = clientKey(req)
      const waitMs = throttle.retryAfterMs(key)
      if (waitMs > 0) {
        res.setHeader('Retry-After', String(Math.ceil(waitMs / 1000)))
        return res.status(429).json({message: 'Too many failed attempts. Try again later.'})
      }

      // Counted before the (slow) check: otherwise any number of parallel requests would
      // all pass the limit above. A correct password clears the counter below.
      throttle.recordFailure(key)
      const valid = await authService.verifyPassword(password)
      if (!valid) {
        return res.status(401).json({message: 'Invalid password'})
      }

      throttle.reset(key)
      const token = authService.createSession()
      res.json({token, mediaToken: authService.mediaTokenFor(token), required: true})
    } catch (_err: unknown) {
      res.status(500).json({message: 'Login failed'})
    }
  })

  app.post('/api/auth/logout', limit(60), (req: Request, res: Response) => {
    const token = authService.extractToken(req)
    if (token) authService.revokeToken(token)
    res.json({success: true})
  })

  app.post('/api/auth/logout-all', limit(20), (req: Request, res: Response) => {
    if (!authService.isRequestAuthenticated(req)) {
      return res.status(401).json({message: 'Authentication required'})
    }
    authService.revokeAllSessions()
    res.json({success: true})
  })
}

export { isSecretSettingOption, createAuthService, createAuthMiddleware, registerAuthRoutes, isProtectedWsPath, allowsQuerySessionToken, createLoginThrottle }
