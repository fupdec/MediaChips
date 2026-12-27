import type { NextFunction, Request, Response } from 'express'
import { FIXED_PORT } from './ports'
import { getBindHost, isLanAccessEnabled } from './lanAccess'
import { ALLOWED_HOSTS_ENV, isLanHostAllowed } from './allowedHosts'
import { isIPv4 } from 'node:net'

function getAllowLan(): boolean {
  return isLanAccessEnabled()
}

function getBindHostForServer(): string {
  return getBindHost()
}

function isLoopbackHost(hostname: string): boolean {
  return ['localhost', '127.0.0.1', '::1'].includes(hostname)
}

function isPrivateIpv4(hostname: string): boolean {
  if (!isIPv4(hostname)) return false
  return /^10\./.test(hostname) ||
    /^192\.168\./.test(hostname) ||
    /^172\.(1[6-9]|2\d|3[0-1])\./.test(hostname)
}

/**
 * Browser origins allowed to call the API. `requestHost` (the Host header) lets a
 * same-origin page through — e.g. the UI opened as http://nas.local:12321 — as long
 * as that Host itself passes the rebinding guard.
 */
function isAllowedOrigin(origin: string | string[] | undefined, requestHost?: string): boolean {
  if (requestHost !== undefined && !isAllowedHostHeader(requestHost)) return false
  if (origin === undefined) return true
  if (typeof origin !== 'string') return false

  try {
    const parsed = new URL(origin)
    if (!['http:', 'https:'].includes(parsed.protocol) || parsed.origin !== origin) return false

    const host = requestHost?.trim().toLowerCase()
    if (isLoopbackHost(hostnameFromHostHeader(parsed.host)) &&
      (!host || isLoopbackHost(hostnameFromHostHeader(host)))) return true
    return parsed.host === host
  } catch {
    return false
  }
}

/** Hostname part of a Host header value ("localhost:3000", "[::1]:3000"). */
function hostnameFromHostHeader(host: string | undefined): string {
  if (!host) return ''
  const value = host.trim().toLowerCase()
  if (value.startsWith('[')) {
    const end = value.indexOf(']')
    return end > 0 ? value.slice(1, end) : ''
  }
  return value.split(':')[0]
}

/**
 * DNS-rebinding guard: a hostile page re-points its own domain at this server and
 * reads the library as same-origin (same-origin GETs carry no Origin header).
 * With LAN access off every legitimate request names a loopback host. With LAN on
 * only names an attacker cannot own pass (IPs, local names, MEDIA_CHIPS_ALLOWED_HOSTS).
 */
function isAllowedHostHeader(host: string | undefined): boolean {
  // A browser always sends Host; a missing one is a bare HTTP/1.0 or in-process caller.
  if (host === undefined) return true
  if (!/^(?:\[[a-f0-9:.]+\]|[a-z0-9_.-]+)(?::\d{1,5})?$/i.test(host)) return false
  try {
    new URL(`http://${host}`)
  } catch {
    return false
  }
  const hostname = hostnameFromHostHeader(host)
  if (isLoopbackHost(hostname)) return true
  return getAllowLan() && isLanHostAllowed(hostname)
}

function createCorsMiddleware() {
  return (req: Request, res: Response, next: NextFunction) => {
    if (!isAllowedHostHeader(req.headers.host)) {
      return res.status(403).json({
        error: 'Host is not allowed',
        hint: `Add this host name to ${ALLOWED_HOSTS_ENV} to open MediaChips through it.`,
      })
    }

    const origin = req.headers.origin
    if (!isAllowedOrigin(origin, req.headers.host)) {
      return res.status(403).json({error: 'Origin is not allowed'})
    }

    res.header('Vary', 'Origin')
    if (origin) {
      res.header('Access-Control-Allow-Origin', origin)
    }
    res.header('Access-Control-Allow-Methods', 'GET, POST, PUT, DELETE, OPTIONS, PATCH')
    res.header('Access-Control-Allow-Headers', 'Origin, X-Requested-With, Content-Type, Accept, Authorization, Content-Disposition, Range, X-MediaChips-Client')
    res.header('Access-Control-Allow-Credentials', 'true')
    res.header('Access-Control-Expose-Headers', 'Content-Disposition, Content-Range, Accept-Ranges, Content-Length')

    if (req.method === 'OPTIONS') {
      return res.sendStatus(200)
    }

    next()
  }
}

export {
  FIXED_PORT,
  getAllowLan,
  getBindHostForServer,
  isLoopbackHost,
  isPrivateIpv4,
  isAllowedOrigin,
  isAllowedHostHeader,
  createCorsMiddleware,
}
