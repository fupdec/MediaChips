import {describe, expect, it, vi} from 'vitest'
import {withSessionGuard} from './socketSession'

function connect(settings: {passwordProtection: boolean; phrase: string}, authenticated: boolean) {
  let revoke = () => {}
  let closed = () => {}
  const stop = vi.fn()
  const ws = {
    readyState: 1, send: vi.fn(), close: vi.fn(), terminate: vi.fn(),
    on: (event: string, listener: () => void) => { if (event === 'close') closed = listener },
  }
  const handler = vi.fn()
  withSessionGuard(handler, () => ({
    onSessionsRevoked: (listener: () => void) => { revoke = listener; return stop },
    loadSecuritySettings: async () => settings,
    isRequestAuthenticated: () => authenticated,
  }))(ws as never, {} as never)
  return {ws, handler, stop, revoke: () => revoke(), close: () => closed()}
}
const settle = () => new Promise((resolve) => setImmediate(resolve))

describe('withSessionGuard', () => {
  it('cuts a socket whose login was ended', async () => {
    const socket = connect({passwordProtection: true, phrase: 'hash'}, false)
    expect(socket.handler).toHaveBeenCalledTimes(1)
    socket.revoke(); await settle()
    expect(socket.ws.terminate).toHaveBeenCalledTimes(1)
  })

  it.each([
    ['is still logged in', {passwordProtection: true, phrase: 'hash'}, true],
    ['needs no login', {passwordProtection: false, phrase: 'hash'}, false],
    ['has no password set yet', {passwordProtection: true, phrase: ''}, false],
  ])('keeps a socket that %s', async (_name, settings, authenticated) => {
    const socket = connect(settings, authenticated)
    socket.revoke(); await settle()
    expect(socket.ws.terminate).not.toHaveBeenCalled()
    expect(socket.ws.close).not.toHaveBeenCalled()
  })

  it('stops listening once the socket is closed', () => {
    const socket = connect({passwordProtection: true, phrase: 'hash'}, false)
    socket.close()
    expect(socket.stop).toHaveBeenCalledTimes(1)
  })
})
