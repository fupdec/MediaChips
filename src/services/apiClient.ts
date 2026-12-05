import axios, { AxiosHeaders, type AxiosRequestConfig, type AxiosResponse } from 'axios'
import { useAppStore } from '@/stores/app'
import { useSettingsStore } from '@/stores/settings'
import { isViteDevProxyMode, resolveApiBaseUrl } from '@/utils/apiBaseUrl'
import { clearAuthToken, getAuthToken } from '@/services/authSession'
import { clientInstanceHeaders } from '@/services/clientInstance'
import type { AppState } from '@/types/stores'

type AppStoreLike = Pick<AppState, 'config' | 'localhost'>

export function getApiBaseUrl(appStore: AppStoreLike = useAppStore()) {
  if (isViteDevProxyMode()) return ''
  return resolveApiBaseUrl(appStore.config) || appStore.localhost || ''
}

export function buildApiUrl(path: string, baseUrl = getApiBaseUrl()) {
  if (!path) return String(baseUrl || '').replace(/\/$/, '')

  if (/^https?:\/\//i.test(path)) return path

  const normalizedPath = path.startsWith('/') ? path : `/${path}`
  const normalizedBase = String(baseUrl || '').replace(/\/$/, '')
  return `${normalizedBase}${normalizedPath}`
}

function withBaseUrl(url: string, config: AxiosRequestConfig = {}) {
  const baseUrl = config.baseURL ?? getApiBaseUrl()
  return buildApiUrl(url, baseUrl)
}

function originOf(url: string): string | null {
  try {
    const base = typeof window !== 'undefined' ? window.location?.href : undefined
    return new URL(url, base || 'http://localhost').origin
  } catch {
    return null
  }
}

/**
 * Whether a request goes to this app's own server. Absolute URLs elsewhere (the
 * license service, third-party APIs) must not get the session token or the client
 * header: the token would leak, and a custom header fails the remote CORS preflight
 * (axios then reports a bare "Network Error").
 */
export function isOwnApiRequest(path: string, baseUrl: string): boolean {
  if (!/^https?:\/\//i.test(path)) return true
  const target = originOf(path)
  if (!target) return false
  if (baseUrl && originOf(baseUrl) === target) return true
  return typeof window !== 'undefined' && window.location?.origin === target
}

function ownApiHeaders(path: string, config: AxiosRequestConfig) {
  if (!isOwnApiRequest(path, config.baseURL ?? getApiBaseUrl())) return {}
  const token = getAuthToken()
  return {
    ...clientInstanceHeaders(),
    ...(token ? { Authorization: `Bearer ${token}` } : {}),
  }
}

function resolveRequestConfig(
  urlOrConfig: string | AxiosRequestConfig,
  config: AxiosRequestConfig = {},
): AxiosRequestConfig {
  if (typeof urlOrConfig === 'string') {
    return {
      ...config,
      headers: {
        ...ownApiHeaders(urlOrConfig, config),
        ...config.headers,
      },
      url: withBaseUrl(urlOrConfig, config),
    }
  }

  return {
    ...urlOrConfig,
    headers: {
      ...ownApiHeaders(urlOrConfig.url || '', urlOrConfig),
      ...urlOrConfig.headers,
    },
    url: withBaseUrl(urlOrConfig.url || '', urlOrConfig),
  }
}

axios.interceptors.response.use(
  (response) => response,
  (error) => {
    // Password checks from settings fail with 401 on purpose and must not lock the app.
    if (error?.response?.status === 401 && !error?.config?.skipAuthLock) {
      const token = getAuthToken()
      const authorization = AxiosHeaders.from(error?.config?.headers).get('Authorization') || null
      // A delayed failure from an earlier login must not clear the current session.
      if (authorization !== (token ? `Bearer ${token}` : null)) return Promise.reject(error)
      clearAuthToken()
      try {
        const settingsStore = useSettingsStore()
        if (settingsStore.passwordProtection === '1') {
          useAppStore().isLocked = true
        }
      } catch {
        // stores may be unavailable during early bootstrap
      }
    }
    return Promise.reject(error)
  },
)

export const apiClient = {
  request<T = unknown>(
    urlOrConfig: string | AxiosRequestConfig,
    config?: AxiosRequestConfig,
  ): Promise<AxiosResponse<T>> {
    if (typeof urlOrConfig === 'string') {
      return axios.request<T>(resolveRequestConfig(urlOrConfig, config))
    }
    return axios.request<T>(resolveRequestConfig(urlOrConfig))
  },

  get<T = unknown>(url: string, config?: AxiosRequestConfig) {
    return axios.request<T>({
      ...resolveRequestConfig(url, config),
      method: 'GET',
    })
  },

  post<T = unknown>(url: string, data?: unknown, config?: AxiosRequestConfig) {
    return axios.request<T>({
      ...resolveRequestConfig(url, config),
      method: 'POST',
      data,
    })
  },

  put<T = unknown>(url: string, data?: unknown, config?: AxiosRequestConfig) {
    return axios.request<T>({
      ...resolveRequestConfig(url, config),
      method: 'PUT',
      data,
    })
  },

  delete<T = unknown>(url: string, config?: AxiosRequestConfig) {
    return axios.request<T>({
      ...resolveRequestConfig(url, config),
      method: 'DELETE',
    })
  },

  patch<T = unknown>(url: string, data?: unknown, config?: AxiosRequestConfig) {
    return axios.request<T>({
      ...resolveRequestConfig(url, config),
      method: 'PATCH',
      data,
    })
  },
}
