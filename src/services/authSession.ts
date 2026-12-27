const AUTH_TOKEN_KEY = 'mediachips_auth_token'
const MEDIA_TOKEN_KEY = 'mediachips_media_token'

export function getAuthToken(): string | null {
  try {
    return sessionStorage.getItem(AUTH_TOKEN_KEY)
  } catch {
    return null
  }
}

/** Query-string token for media/img/video URLs. Falls back to the session token. */
export function getMediaToken(): string | null {
  try {
    return sessionStorage.getItem(MEDIA_TOKEN_KEY) || getAuthToken()
  } catch {
    return getAuthToken()
  }
}

export function setAuthToken(token: string, mediaToken?: string | null): void {
  try {
    sessionStorage.setItem(AUTH_TOKEN_KEY, token)
    if (mediaToken) sessionStorage.setItem(MEDIA_TOKEN_KEY, mediaToken)
    else sessionStorage.removeItem(MEDIA_TOKEN_KEY)
  } catch {
    // ignore storage failures
  }
}

export function clearAuthToken(): void {
  try {
    sessionStorage.removeItem(AUTH_TOKEN_KEY)
    sessionStorage.removeItem(MEDIA_TOKEN_KEY)
  } catch {
    // ignore storage failures
  }
}

/** Build a ws:// URL for a server WebSocket route; browsers can't set headers on upgrade, so the session token rides in the query. */
export function buildAuthedWsUrl(baseHttpUrl: string, route: string): string {
  const base = (baseHttpUrl || '').replace(/^http/, 'ws').replace(/\/+$/, '')
  const token = getMediaToken()
  return base + route + (token ? `?token=${encodeURIComponent(token)}` : '')
}
