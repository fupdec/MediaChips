import {toRaw} from 'vue'

// Electron cannot clone Vue proxies. Even a plain patch can contain reactive tags or values.
export function mediaIpcPayload<T>(value: T): T {
  if (value == null || typeof value !== 'object') return value
  const raw = toRaw(value)
  if (Array.isArray(raw)) return raw.map(mediaIpcPayload) as T
  if (Object.getPrototypeOf(raw) !== Object.prototype) return raw
  return Object.fromEntries(Object.entries(raw).map(([key, field]) => [key, mediaIpcPayload(field)])) as T
}
