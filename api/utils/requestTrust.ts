import type {Request} from 'express'

const LOOPBACK_HOSTS = new Set(['localhost', '127.0.0.1', '::1'])
const FORWARDED_HEADERS = ['forwarded', 'x-forwarded-for', 'x-forwarded-host', 'x-forwarded-proto', 'x-real-ip'] as const

export function isLoopbackAddress(address: string | undefined | null): boolean {
  if (!address) return false
  const value = address.replace(/^::ffff:/i, '').toLowerCase()
  return value === '127.0.0.1' || value === '::1' || value.startsWith('127.')
}

export function isLoopbackHost(rawHost: string | undefined | null): boolean {
  let host = String(rawHost || '').trim().toLowerCase().replace(/\.$/, '')
  if (!host) return false
  if (host.startsWith('[')) {
    const end = host.indexOf(']')
    host = end > 0 ? host.slice(1, end) : ''
  } else if ((host.match(/:/g) || []).length <= 1) {
    host = host.split(':')[0]
  }
  return LOOPBACK_HOSTS.has(host) || host.startsWith('127.')
}

function headerValue(headers: Request['headers'] | undefined, name: string): string {
  const raw = headers?.[name]
  if (Array.isArray(raw)) return raw.filter(Boolean).join(',')
  return typeof raw === 'string' ? raw : ''
}

function hasForwardedClient(headers: Request['headers'] | undefined): boolean {
  return FORWARDED_HEADERS.some((name) => headerValue(headers, name).trim())
}

function trustProxyEnabled(): boolean {
  return ['1', 'true', 'yes', 'on'].includes(String(process.env.MEDIA_CHIPS_TRUST_PROXY || '').toLowerCase())
}

/**
 * Owner sitting at this machine. Use the raw Host header, not req.hostname:
 * with trust proxy, Express fills hostname from X-Forwarded-Host.
 * A reverse proxy on the same host is never treated as local setup.
 */
export function isLocalSetupRequest(req: Pick<Request, 'socket'> & {headers?: Request['headers']; hostname?: string}): boolean {
  if (trustProxyEnabled()) return false
  if (hasForwardedClient(req.headers)) return false
  const host = headerValue(req.headers, 'host')
  return isLoopbackAddress(req.socket?.remoteAddress) && isLoopbackHost(host)
}
