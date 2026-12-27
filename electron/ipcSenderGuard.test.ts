// @vitest-environment node
import {beforeEach, describe, expect, it, vi} from 'vitest'

vi.mock('electron', () => ({ipcMain: {}}))

import {installIpcSenderGuard, isTrustedSenderUrl, setTrustedRendererUrl} from './ipcSenderGuard'

type Listener = (...args: any[]) => unknown

function fakeIpcMain() {
  const handlers = new Map<string, Listener>()
  const listeners = new Map<string, Listener>()
  return {
    handlers,
    listeners,
    handle: vi.fn((channel: string, listener: Listener) => { handlers.set(channel, listener) }),
    handleOnce: vi.fn((channel: string, listener: Listener) => { handlers.set(channel, listener) }),
    on: vi.fn((channel: string, listener: Listener) => { listeners.set(channel, listener) }),
    once: vi.fn((channel: string, listener: Listener) => { listeners.set(channel, listener) }),
  }
}

const frame = (url: string) => {
  const mainFrame = {url}
  return {senderFrame: mainFrame, sender: {mainFrame}}
}

describe('isTrustedSenderUrl', () => {
  it('accepts the renderer origin only', () => {
    expect(isTrustedSenderUrl('http://localhost:12321/#/media', 'http://localhost:12321/')).toBe(true)
    expect(isTrustedSenderUrl('http://localhost:3000/', 'http://localhost:12321/')).toBe(false)
  })

  it.each([
    'https://www.youtube.com/embed/x',
    'http://192.168.1.5:12321/',
    'file:///etc/passwd',
    'data:text/html,<b>x</b>',
    'about:blank',
    '',
  ])('refuses %s', (url) => {
    expect(isTrustedSenderUrl(url, 'http://localhost:12321/')).toBe(false)
  })

  it('rejects all pages before the renderer URL is known', () => {
    expect(isTrustedSenderUrl('http://127.0.0.1:4000/', null)).toBe(false)
    expect(isTrustedSenderUrl('https://evil.example/', null)).toBe(false)
  })
})

describe('installIpcSenderGuard', () => {
  let ipc: ReturnType<typeof fakeIpcMain>

  beforeEach(() => {
    ipc = fakeIpcMain()
    setTrustedRendererUrl(() => 'http://localhost:12321/')
    installIpcSenderGuard(ipc as never)
    vi.spyOn(console, 'warn').mockImplementation(() => {})
  })

  it('runs invoke handlers for the app and rejects other frames', async () => {
    const handler = vi.fn(() => 'ok')
    ipc.handle('openPath', handler)
    const wrapped = ipc.handlers.get('openPath')!

    expect(wrapped(frame('http://localhost:12321/'), '/x')).toBe('ok')
    expect(handler).toHaveBeenCalledWith(frame('http://localhost:12321/'), '/x')
    expect(() => wrapped(frame('https://evil.example/'), '/x')).toThrow('Untrusted IPC sender')
    expect(handler).toHaveBeenCalledTimes(1)
  })

  it('answers a refused sendSync with null instead of hanging the renderer', () => {
    const listener = vi.fn((event: {returnValue?: unknown}) => { event.returnValue = 'data:image/png;base64,' })
    ipc.on('media-drag:read-data-url', listener)
    const event: {senderFrame: {url: string}; returnValue?: unknown} = frame('https://evil.example/')

    ipc.listeners.get('media-drag:read-data-url')!(event, '/Users/me/.ssh/id_rsa')
    expect(listener).not.toHaveBeenCalled()
    expect(event.returnValue).toBeNull()
  })

  it('rejects same-origin subframes and unavailable configuration', () => {
    const event = frame('http://localhost:12321/')
    const listener = vi.fn()
    ipc.on('closeApp', listener)
    const send = ipc.listeners.get('closeApp')!
    send({...event, senderFrame: {...event.senderFrame}})
    setTrustedRendererUrl(() => { throw new Error('Unavailable') })
    send(event)
    expect(listener).not.toHaveBeenCalled()
  })

  it('refuses a destroyed frame', () => {
    const listener = vi.fn()
    ipc.on('closeApp', listener)
    const destroyed = {get senderFrame(): never { throw new Error('Render frame was disposed') }}
    ipc.listeners.get('closeApp')!(destroyed)
    expect(listener).not.toHaveBeenCalled()
  })

  it('wraps only once', () => {
    const before = ipc.handle
    installIpcSenderGuard(ipc as never)
    expect(ipc.handle).toBe(before)
  })
})
