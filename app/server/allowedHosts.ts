import net from 'net'
import os from 'os'

/**
 * Host header policy for LAN mode (DNS-rebinding guard).
 *
 * A rebinding attack needs a DNS name the attacker controls that later resolves to
 * this server, so the browser keeps sending that name as Host. Anything a hostile
 * page cannot register is safe to accept:
 *  - IP literals (the user typed an address; covers LAN, VPN and Tailscale IPs);
 *  - single-label names (`nas`, `mediachips`) and private suffixes (`.local`, `.lan`, …);
 *  - this machine's own hostname and MEDIA_CHIPS_PUBLIC_HOST;
 *  - names the owner lists in MEDIA_CHIPS_ALLOWED_HOSTS (reverse proxy domains).
 */

const PRIVATE_SUFFIXES = ['.local', '.lan', '.home.arpa', '.internal', '.localhost']

export const ALLOWED_HOSTS_ENV = 'MEDIA_CHIPS_ALLOWED_HOSTS'

export interface LanHostPolicyOptions {
  /** Raw MEDIA_CHIPS_ALLOWED_HOSTS value: comma/space separated, `*.example.com` and `*` supported. */
  allowedHostsEnv?: string | null
  /** Raw MEDIA_CHIPS_PUBLIC_HOST value. */
  publicHostEnv?: string | null
  machineHostname?: string | null
}

/** Strip scheme, path, port and brackets, lower-case: "https://Media.Example.com:443/x" -> "media.example.com". */
export function normalizeHostname(value: string | null | undefined): string {
  let host = String(value ?? '').trim().toLowerCase()
  if (!host) return ''
  host = host.replace(/^[a-z][a-z0-9+.-]*:\/\//, '').replace(/[/?#].*$/, '')
  if (host.startsWith('[')) {
    const end = host.indexOf(']')
    return end > 0 ? host.slice(1, end) : ''
  }
  // Bare IPv6 without brackets has several colons; leave it whole.
  if ((host.match(/:/g) || []).length > 1) return host
  return host.split(':')[0].replace(/\.$/, '')
}

export function parseAllowedHosts(raw: string | null | undefined): string[] {
  return String(raw ?? '')
    .split(/[\s,]+/)
    .map((entry) => {
      const trimmed = entry.trim().toLowerCase()
      if (trimmed === '*') return '*'
      if (trimmed.startsWith('*.')) return '*.' + normalizeHostname(trimmed.slice(2))
      return normalizeHostname(trimmed)
    })
    .filter(Boolean)
}

function matchesAllowedEntry(hostname: string, entry: string): boolean {
  if (entry === '*') return true
  if (entry.startsWith('*.')) {
    const suffix = entry.slice(1)
    return hostname.endsWith(suffix) && hostname.length > suffix.length
  }
  return hostname === entry
}

/** Whether a Host header hostname may reach the server while it listens on the LAN. */
export function isLanHostAllowed(rawHostname: string, options: LanHostPolicyOptions = {}): boolean {
  const hostname = normalizeHostname(rawHostname)
  if (!hostname) return false
  if (net.isIP(hostname)) return true
  if (!hostname.includes('.')) return true
  if (PRIVATE_SUFFIXES.some((suffix) => hostname.endsWith(suffix))) return true

  const machine = normalizeHostname(options.machineHostname ?? safeMachineHostname())
  if (machine && (hostname === machine || hostname === `${machine}.local`)) return true

  const publicHost = normalizeHostname(options.publicHostEnv ?? process.env.MEDIA_CHIPS_PUBLIC_HOST)
  if (publicHost && hostname === publicHost) return true

  return parseAllowedHosts(options.allowedHostsEnv ?? process.env[ALLOWED_HOSTS_ENV])
    .some((entry) => matchesAllowedEntry(hostname, entry))
}

/** Names from MEDIA_CHIPS_ALLOWED_HOSTS / MEDIA_CHIPS_PUBLIC_HOST, which also count as trusted browser origins. */
export function isExplicitlyAllowedHost(rawHostname: string, options: LanHostPolicyOptions = {}): boolean {
  const hostname = normalizeHostname(rawHostname)
  if (!hostname) return false
  const publicHost = normalizeHostname(options.publicHostEnv ?? process.env.MEDIA_CHIPS_PUBLIC_HOST)
  if (publicHost && hostname === publicHost) return true
  return parseAllowedHosts(options.allowedHostsEnv ?? process.env[ALLOWED_HOSTS_ENV])
    .some((entry) => entry !== '*' && matchesAllowedEntry(hostname, entry))
}

function safeMachineHostname(): string {
  try {
    return os.hostname()
  } catch {
    return ''
  }
}
