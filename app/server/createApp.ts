import {libraryMaintenanceMiddleware} from './libraryMaintenance'
import type { Express, Request, RequestHandler, Response, Router, NextFunction } from 'express'
import {projectPath} from '../../shared/projectRoot'
import history from 'connect-history-api-fallback'
import express from 'express'
import { normalizeApiPath } from '../../api/utils/normalizeApiPath'
import { createCorsMiddleware } from './constants'
import { isLoopbackHost } from '../../api/utils/requestTrust'

/** Applied to every response: media URLs can carry a session token in the query. */
function applySecurityHeaders(_req: Request, res: Response, next: NextFunction) {
  res.setHeader('X-Content-Type-Options', 'nosniff')
  res.setHeader('Referrer-Policy', 'no-referrer')
  res.setHeader('X-Frame-Options', 'SAMEORIGIN')
  // Plain `same-origin` cuts the link to the cloud sign-in window, and the app can no longer close it.
  res.setHeader('Cross-Origin-Opener-Policy', 'same-origin-allow-popups')
  res.setHeader(
    'Permissions-Policy',
    'camera=(), microphone=(), geolocation=(), payment=(), usb=(), clipboard-write=(self)',
  )
  next()
}

function createExpressApp() {
  const app = express()
  const router = express.Router()

  if (['1', 'true', 'yes', 'on'].includes(String(process.env.MEDIA_CHIPS_TRUST_PROXY || '').toLowerCase())) {
    app.set('trust proxy', 1)
  }

  app.use(createCorsMiddleware())
  app.use(applySecurityHeaders)
  app.use((req: Request, res: Response, next: NextFunction) => {
    const trustedProxy = ['1', 'true', 'yes', 'on'].includes(String(process.env.MEDIA_CHIPS_TRUST_PROXY || '').toLowerCase())
    const forwarded = String(req.headers['x-forwarded-proto'] || '').split(',')[0].trim()
    if (req.secure || (trustedProxy && forwarded === 'https')) {
      res.setHeader('Strict-Transport-Security', 'max-age=15552000; includeSubDomains')
    }
    next()
  })

  app.use(express.json({
    limit: '16mb',
  }))

  app.use(express.urlencoded({extended: true, limit: '1mb'}))

  app.use((req: Request, res: Response, next: NextFunction) => {
    if (req.url.toLowerCase().startsWith('/api/')) {
      const normalized = normalizeApiPath(req.url)
      if (normalized !== req.url) {
        req.url = normalized
      }
    }
    next()
  })

  app.use((req: Request, res: Response, next: NextFunction) => {
    if (process.env.NODE_ENV === 'production') {
      next()
      return
    }

    const url = (req.originalUrl || req.url).split('?')[0]
    const isTranscodeStream = req.method === 'GET' && /\/api\/video\/\d+\/transcode\/stream(?:\?|$)/.test(url)
    const isQuietRoute = /^\/api\/(?:get-file|check-file|check-files|health|ping|auth\/status)(?:\?|$)/.test(url.split('?')[0])

    if (isTranscodeStream) {
      console.log(`${new Date().toISOString()} [transcode] ${req.method} ${url} ${req.headers.origin || 'no origin'}`)
    } else if (!isQuietRoute && !url.startsWith('/api/services/')) {
      console.log(`${new Date().toISOString()} ${req.method} ${url} ${req.headers.origin || 'no origin'}`)
    }

    next()
  })

  app.use(libraryMaintenanceMiddleware)

  // The router is not mounted here: it carries video streams, so it must come after
  // the password check (see mountProtectedRouter).
  return {app, router}
}

/** The password check first, then the router — in the other order its routes need no login. */
function mountProtectedRouter(app: Express, router: Router, authMiddleware: RequestHandler) {
  app.use(authMiddleware)
  app.use(router)
}

/**
 * Electron opens the UI on localhost but calls the API and loads media from 127.0.0.1.
 * CSP 'self' treats them as different origins, so a page opened over loopback also gets
 * the 127.0.0.1 spelling of its own port. Pages opened over the network get nothing extra.
 */
function loopbackCspSources(host: string | undefined): {http: string; ws: string} {
  if (!isLoopbackHost(host)) return {http: '', ws: ''}
  const port = /:\d{1,5}$/.exec(host ?? '')?.[0] ?? ''
  return {http: ` http://127.0.0.1${port}`, ws: ` ws://127.0.0.1${port}`}
}

function setupStaticApp(app: Express, staticDir: string = projectPath('dist')) {
  const src = staticDir
  const spaHistory = history({
    disableDotRule: true,
    verbose: false,
  })

  // Never run SPA fallback for API/socket — rewriting /api/* to pathname
  // strips ?url= and breaks /api/get-file thumbs when static is registered
  // before (or ahead of) the get-file route in the middleware stack.
  const skipApiAndSockets = (req: Request, res: Response, next: NextFunction) => {
    const path = (req.path || req.url || '').split('?')[0].toLowerCase()
    if (path.startsWith('/api/') || path.startsWith('/socket.io/')) {
      next()
      return
    }
    spaHistory(req, res, next)
  }

  // The renderer runs with a preload bridge, so injected script must not execute even if
  // some markup slips through: no inline/eval script, no plugins, no base-tag hijack.
  // LAN peers use HTTP and WebSockets; keep those permissions scoped to connections.
  app.use((req: Request, res: Response, next: NextFunction) => {
    if (!(req.path || '').toLowerCase().startsWith('/api/')) {
      const loopback = loopbackCspSources(req.headers.host)
      res.setHeader(
        'Content-Security-Policy',
        [
          "default-src 'self'",
          "script-src 'self' 'wasm-unsafe-eval'",
          "worker-src 'self' blob:",
          "style-src 'self' 'unsafe-inline'",
          "font-src 'self' data:",
          // Search results (TMDB, Openverse, scrapers) show previews straight from the provider.
          `img-src 'self'${loopback.http} https: data: blob:`,
          `media-src 'self'${loopback.http} blob: data:`,
          `connect-src 'self'${loopback.http}${loopback.ws} https://mediachips.app blob: data:`,
          "frame-src 'self' blob:",
          "object-src 'none'",
          "base-uri 'none'",
          "form-action 'self'",
          "frame-ancestors 'self'",
        ].join('; '),
      )
    }
    next()
  })

  app.use(express.static(src))
  app.use(skipApiAndSockets)
  app.use(express.static(src))
}

export { createExpressApp, mountProtectedRouter, setupStaticApp, applySecurityHeaders }
