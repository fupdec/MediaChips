import type { VForm } from 'vuetify/components'
import axios from 'axios'

export type VFormInstance = VForm | null

export function getErrorStatus(error: unknown): number | undefined {
  return (error as { response?: { status?: number } })?.response?.status
}

export function getErrorResponseData<T = unknown>(error: unknown): T | undefined {
  return (error as { response?: { data?: T } })?.response?.data
}

/** Prefer the actionable body (Express `<pre>`, JSON message) over a raw HTML dump. */
function cleanApiErrorBody(raw: string): string {
  const trimmed = raw.trim()
  if (!trimmed) return ''

  const pre = trimmed.match(/<pre[^>]*>([\s\S]*?)<\/pre>/i)
  if (pre?.[1]) {
    return pre[1].replace(/<[^>]+>/g, '').replace(/\s+/g, ' ').trim()
  }

  // Full HTML pages are useless in a toast — keep only a short HTTP hint upstream.
  if (/^\s*</.test(trimmed) || /<!DOCTYPE/i.test(trimmed)) return ''

  return trimmed.replace(/\s+/g, ' ').trim()
}

export function getApiErrorMessage(error: unknown, fallback = 'Request failed'): string {
  if (axios.isAxiosError(error)) {
    const data = error.response?.data
    if (typeof data === 'string') {
      const cleaned = cleanApiErrorBody(data)
      if (cleaned) return cleaned
    }
    if (data && typeof data === 'object' && 'message' in data) {
      const message = (data as { message?: unknown }).message
      if (typeof message === 'string' && message.trim()) return message.trim()
    }

    const status = error.response?.status
    if (status && error.message.trim()) {
      // e.g. "Request failed with status code 404" — keep, users need the code.
      return error.message.trim()
    }
  }

  if (error instanceof Error && error.message.trim()) return error.message.trim()

  // Some helpers wrap the original axios error on `cause`.
  if (error && typeof error === 'object' && 'cause' in error) {
    const cause = (error as {cause?: unknown}).cause
    if (cause && cause !== error) {
      const nested = getApiErrorMessage(cause, '')
      if (nested) return nested
    }
  }

  return fallback
}
