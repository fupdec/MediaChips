import type {Request} from 'express'

const LOOPBACK_HOSTS = new Set(['localhost', '127.0.0.1', '::1'])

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

/**
 * Owner sitting at this machine. A reverse proxy on the same host still fails
 * the Host check, so published internet names cannot use the setup exception.
 */
export function isLocalSetupRequest(req: Pick<Request, 'socket' | 'hostname'> & {headers?: {host?: string}}): boolean {
  const host = req.hostname || req.headers?.host
  return isLoopbackAddress(req.socket?.remoteAddress) && isLoopbackHost(host)
}
