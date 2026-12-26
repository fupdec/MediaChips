import type { Request } from 'express'
import type { AppWebSocket, WsHandler } from '../types/websockets'
import { getAuthService } from '../server/authRegistry'

type SocketAuth = Pick<ReturnType<typeof getAuthService>, 'onSessionsRevoked' | 'loadSecuritySettings' | 'isRequestAuthenticated'>

/**
 * The login is checked when a socket connects. Without this, a client whose session was ended
 * by a password change could go on moving files over the socket it already had.
 */
export function withSessionGuard(handler: WsHandler, auth: () => SocketAuth = getAuthService): WsHandler {
  return (ws: AppWebSocket, req: Request) => {
    const service = auth()
    const stop = service.onSessionsRevoked(() => {
      void service.loadSecuritySettings().then(({passwordProtection, phrase}) => {
        // The switch is turned on before a password is typed; until then there is nothing to protect.
        if (!passwordProtection || !phrase || service.isRequestAuthenticated(req)) return
        // Not close(): that waits for the client's answer and keeps accepting messages meanwhile.
        if (ws.terminate) ws.terminate()
        else ws.close()
      }).catch((error: unknown) => {
        console.warn('Failed to recheck a WebSocket session:', error)
      })
    })
    ws.on('close', stop)
    return handler(ws, req)
  }
}
