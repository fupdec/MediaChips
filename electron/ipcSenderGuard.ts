import {ipcMain} from 'electron'

/**
 * Only the app's own pages may talk to the main process. The preload bridge
 * exposes file reads, `shell.openPath` and window control; navigation is already
 * pinned to the app origin (navigationGuard.ts), and this check makes every IPC
 * handler refuse a frame from anywhere else too (an embedded third-party iframe,
 * a page that slipped past navigation, a destroyed frame).
 */

const LOOPBACK_HOSTS = new Set(['localhost', '127.0.0.1', '[::1]'])

type SenderLike = {senderFrame?: {url?: string} | null}

type GuardTarget = Pick<typeof ipcMain, 'handle' | 'handleOnce' | 'on' | 'once'>

let getTrustedRendererUrl: (() => string) | null = null

/** The renderer URL the app windows load; its origin is the only trusted one. */
export function setTrustedRendererUrl(getter: () => string): void {
  getTrustedRendererUrl = getter
}

function parseOrigin(rawUrl: string | undefined | null): URL | null {
  if (!rawUrl) return null
  try {
    const parsed = new URL(rawUrl)
    return ['http:', 'https:'].includes(parsed.protocol) ? parsed : null
  } catch {
    return null
  }
}

/** Pure check: the sender is a loopback http(s) page with the renderer's origin (when known). */
export function isTrustedSenderUrl(senderUrl: string | undefined | null, trustedUrl?: string | null): boolean {
  const sender = parseOrigin(senderUrl)
  if (!sender || !LOOPBACK_HOSTS.has(sender.hostname.toLowerCase())) return false
  const trusted = parseOrigin(trustedUrl)
  return !trusted || trusted.origin === sender.origin
}

export function isTrustedIpcEvent(event: SenderLike): boolean {
  let trustedUrl: string | null = null
  try {
    trustedUrl = getTrustedRendererUrl ? getTrustedRendererUrl() : null
  } catch {
    trustedUrl = null
  }
  let senderUrl: string | undefined
  try {
    senderUrl = event.senderFrame?.url
  } catch {
    // Accessing a frame that navigated away or was destroyed throws.
    return false
  }
  return isTrustedSenderUrl(senderUrl, trustedUrl)
}

function warnRejected(channel: string, event: SenderLike) {
  let sender = '(unknown)'
  try {
    const url = event.senderFrame?.url
    // Log the origin only: paths and queries may carry file names or tokens.
    if (url) sender = parseOrigin(url)?.origin ?? url.split(':')[0] + ':'
  } catch {
    sender = '(destroyed frame)'
  }
  console.warn(`[ipc] Refused "${channel}" from untrusted sender ${sender}`)
}

type AnyListener = (event: never, ...args: never[]) => unknown

/**
 * Wrap ipcMain registration so every handler checks its sender first. Call once,
 * before any handler is registered. Refused `invoke` calls reject; refused
 * `sendSync` calls get `null` so the renderer does not hang.
 */
export function installIpcSenderGuard(target: GuardTarget = ipcMain): void {
  const marker = target as GuardTarget & {__senderGuard?: boolean}
  if (marker.__senderGuard) return
  marker.__senderGuard = true

  const wrapInvoke = (channel: string, listener: AnyListener) =>
    (event: SenderLike, ...args: unknown[]) => {
      if (!isTrustedIpcEvent(event)) {
        warnRejected(channel, event)
        throw new Error('Untrusted IPC sender')
      }
      return (listener as (...all: unknown[]) => unknown)(event, ...args)
    }

  const wrapEvent = (channel: string, listener: AnyListener) =>
    (event: SenderLike & {returnValue?: unknown}, ...args: unknown[]) => {
      if (!isTrustedIpcEvent(event)) {
        warnRejected(channel, event)
        event.returnValue = null
        return
      }
      return (listener as (...all: unknown[]) => unknown)(event, ...args)
    }

  const handle = target.handle.bind(target)
  const handleOnce = target.handleOnce.bind(target)
  const on = target.on.bind(target)
  const once = target.once.bind(target)

  target.handle = ((channel: string, listener: AnyListener) =>
    handle(channel, wrapInvoke(channel, listener) as never)) as typeof target.handle
  target.handleOnce = ((channel: string, listener: AnyListener) =>
    handleOnce(channel, wrapInvoke(channel, listener) as never)) as typeof target.handleOnce
  target.on = ((channel: string, listener: AnyListener) =>
    on(channel, wrapEvent(channel, listener) as never)) as typeof target.on
  target.once = ((channel: string, listener: AnyListener) =>
    once(channel, wrapEvent(channel, listener) as never)) as typeof target.once
}
