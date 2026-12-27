import os from 'node:os'
import type { WebContents } from 'electron'
import {isTrustedIpcEvent} from './ipcSenderGuard'

export function bindWindowSystemInfo(contents: WebContents) {
  // Keep the synchronous preload API local to this window's main frame.
  contents.ipc.on('preload:system-info', event => {
    event.returnValue = event.sender === contents && isTrustedIpcEvent(event) ? {
      platform: os.platform(),
      homedir: os.homedir(),
      tmpdir: os.tmpdir(),
      arch: os.arch(),
      type: os.type(),
      version: os.version(),
      systemVersion: process.getSystemVersion(),
    } : null
  })
}
