import {buildApiUrl} from './apiClient'
import {getAuthToken} from './authSession'
import {clientInstanceHeaders} from './clientInstance'
import {HEAVY_TASK_BUSY_CODE, type HeavyTaskBusyResponse} from '@shared/heavyTaskConflict'

export class ApiHttpError extends Error {
  status: number
  /** Set when the server refused to start because another client runs a conflicting heavy task. */
  heavyTaskBusy?: HeavyTaskBusyResponse

  constructor(status: number, message: string, heavyTaskBusy?: HeavyTaskBusyResponse) {
    super(message)
    this.name = 'ApiHttpError'
    this.status = status
    this.heavyTaskBusy = heavyTaskBusy
  }
}

/** A 409 heavy-task refusal becomes a localized "wait for X on another device" error. */
async function heavyTaskBusyError(response: Response): Promise<ApiHttpError | null> {
  if (response.status !== 409) return null
  let body: Partial<HeavyTaskBusyResponse> | null = null
  try {
    body = await response.json() as Partial<HeavyTaskBusyResponse>
  } catch {
    return null
  }
  if (body?.code !== HEAVY_TASK_BUSY_CODE || !body.blockedBy) return null
  const {heavyTaskBusyTexts} = await import('./heavyTaskBusy')
  const {text} = await heavyTaskBusyTexts(body.blockedBy, true)
  return new ApiHttpError(409, text, body as HeavyTaskBusyResponse)
}

export function buildApiRequestHeaders(withJson = false): Record<string, string> {
  const token = getAuthToken()
  return {
    ...(withJson ? {'Content-Type': 'application/json'} : {}),
    ...clientInstanceHeaders(),
    ...(token ? {Authorization: `Bearer ${token}`} : {}),
  }
}

function withQuery(
  path: string,
  query?: Record<string, string | number | boolean | undefined | null>,
) {
  if (!query) return path
  const params = new URLSearchParams()
  for (const [key, value] of Object.entries(query)) {
    if (value === undefined || value === null) continue
    params.set(key, String(value))
  }
  const qs = params.toString()
  return qs ? `${path}?${qs}` : path
}

export async function readNdjsonStream<T = unknown>(
  body: ReadableStream<Uint8Array>,
  onEvent: (event: T) => void,
  options: {
    ignoreMalformed?: boolean
    beforeRead?: () => void | Promise<void>
  } = {},
) {
  const reader = body.getReader()
  const decoder = new TextDecoder()
  let buffer = ''

  const emitLine = (line: string) => {
    if (!line.trim()) return
    let event: T
    try {
      event = JSON.parse(line) as T
    } catch (error) {
      if (options.ignoreMalformed) return
      throw error
    }
    onEvent(event)
  }

  let exhausted = false
  try {
    while (true) {
      if (options.beforeRead) await options.beforeRead()
      const {value, done} = await reader.read()
      if (done) {
        exhausted = true
        break
      }

      buffer += decoder.decode(value, {stream: true})
      const lines = buffer.split('\n')
      buffer = lines.pop() || ''

      for (const line of lines) emitLine(line)
    }

    emitLine(buffer + decoder.decode())
  } finally {
    try {
      // Stop downloading if parsing, event handling or the pause hook fails.
      if (!exhausted) await reader.cancel()
    } catch {
      // Cancellation must not replace the original failure.
    } finally {
      reader.releaseLock()
    }
  }
}

export async function fetchApiJson<T = unknown>(
  path: string,
  options: {
    method?: string
    body?: unknown
    signal?: AbortSignal
    query?: Record<string, string | number | boolean | undefined | null>
  } = {},
): Promise<T> {
  const method = options.method || (options.body !== undefined ? 'POST' : 'GET')
  const withJson = options.body !== undefined || method !== 'GET'
  const response = await fetch(buildApiUrl(withQuery(path, options.query)), {
    method,
    headers: buildApiRequestHeaders(withJson),
    signal: options.signal,
    body: options.body !== undefined ? JSON.stringify(options.body) : undefined,
  })

  if (!response.ok) {
    throw new ApiHttpError(response.status, response.statusText || 'Request failed')
  }

  return response.json() as Promise<T>
}

export async function postApiNdjsonStream<T = unknown>(
  path: string,
  options: {
    body?: unknown
    signal?: AbortSignal
    query?: Record<string, string | number | boolean | undefined | null>
    ignoreMalformed?: boolean
    beforeRead?: () => void | Promise<void>
    errorMessage?: string
  },
  onEvent: (event: T) => void,
) {
  const response = await fetch(buildApiUrl(withQuery(path, options.query)), {
    method: 'POST',
    headers: buildApiRequestHeaders(true),
    signal: options.signal,
    body: JSON.stringify(options.body ?? {}),
  })

  if (!response.ok) {
    const busy = await heavyTaskBusyError(response)
    if (busy) throw busy
  }
  if (!response.ok || !response.body) {
    throw new ApiHttpError(
      response.status,
      response.statusText || options.errorMessage || 'Stream request failed',
    )
  }

  await readNdjsonStream(response.body, onEvent, {
    ignoreMalformed: options.ignoreMalformed,
    beforeRead: options.beforeRead,
  })
}
