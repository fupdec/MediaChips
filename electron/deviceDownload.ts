import fs from 'fs'
import path from 'path'
import {randomUUID} from 'crypto'
import {Readable, Transform} from 'stream'
import {pipeline} from 'stream/promises'
import type {ReadableStream as WebReadableStream} from 'stream/web'
import {app, BrowserWindow, dialog, ipcMain, net, type IpcMainInvokeEvent} from 'electron'
import type {DeviceDownloadRequest, DeviceDownloadStart, DeviceDownloadStatus} from '../shared/electron/ipc'

const PROGRESS_INTERVAL_MS = 500
/** The only server route this saves from; the bridge must not become a general downloader. */
const DOWNLOAD_ROUTE = /^\/api\/Media\/\d+\/copies\/download$/

export function parseDownloadUrl(raw: unknown): string | null {
  try {
    const url = new URL(String(raw || ''))
    return ['http:', 'https:'].includes(url.protocol) && DOWNLOAD_ROUTE.test(url.pathname) ? url.toString() : null
  } catch {
    return null
  }
}

/** A file name suggested in the save dialog; it can come from a remote source, so no folders or control characters. */
export function safeFileName(raw: unknown): string {
  const name = String(raw || '').replace(/[<>:"/\\|?*\x00-\x1f]/g, '_').replace(/[. ]+$/, '').trim()
  return name || 'download'
}

export function downloadErrorCode(error: unknown): string {
  const code = (error as {code?: string} | null)?.code || ''
  if (['ENOSPC', 'EDQUOT'].includes(code)) return 'no_space'
  if (['EACCES', 'EPERM', 'EROFS'].includes(code)) return 'permission_denied'
  return 'download_failed'
}

/**
 * Streams the file into `partial` and puts it in place only when it is complete, so an interrupted
 * download never leaves a truncated file, and saving over the original itself stays harmless.
 */
export async function downloadToFile(options: {
  url: string
  token?: string
  filePath: string
  partial: string
  signal: AbortSignal
  fetchFile: (url: string, init: {headers: Record<string, string>; signal: AbortSignal}) => Promise<Response>
  onProgress?: (received: number, total: number | null) => void
}): Promise<number> {
  const {url, token, filePath, partial, signal, onProgress} = options
  try {
    const response = await options.fetchFile(url, {headers: token ? {Authorization: `Bearer ${token}`} : {}, signal})
    if (response.status !== 200 || !response.body) {
      await response.body?.cancel().catch(() => {})
      throw new Error(`Unexpected response: ${response.status}`)
    }
    const length = Number(response.headers.get('content-length') || NaN)
    // A compressed response reports the size on the wire, not the size of the file.
    const total = Number.isFinite(length) && !response.headers.get('content-encoding') ? length : null
    let received = 0
    await pipeline(
      Readable.fromWeb(response.body as unknown as WebReadableStream),
      new Transform({transform(chunk: Buffer, _encoding, callback) {
        received += chunk.length
        onProgress?.(received, total)
        callback(null, chunk)
      }}),
      fs.createWriteStream(partial, {flags: 'wx'}),
      {signal},
    )
    if (total !== null && received !== total) throw new Error('Incomplete download')
    signal.throwIfAborted()
    if (path.dirname(partial) === path.dirname(filePath)) await fs.promises.rename(partial, filePath)
    else await fs.promises.copyFile(partial, filePath)
    return received
  } finally {
    await fs.promises.rm(partial, {force: true}).catch(() => {})
  }
}

/** Saves originals to this computer inside the app; progress goes to the window that asked. */
export function registerDeviceDownloadIpc() {
  const active = new Map<string, {controller: AbortController; partial: string}>()

  ipcMain.handle('deviceDownload:start', async (event: IpcMainInvokeEvent, request: DeviceDownloadRequest): Promise<DeviceDownloadStart> => {
    const url = parseDownloadUrl(request?.url)
    if (!url) return {error: 'invalid_url'}
    const win = BrowserWindow.fromWebContents(event.sender)
    const dialogOptions = {defaultPath: path.join(app.getPath('downloads'), safeFileName(request.name))}
    const choice = win && !win.isDestroyed()
      ? await dialog.showSaveDialog(win, dialogOptions)
      : await dialog.showSaveDialog(dialogOptions)
    if (choice.canceled || !choice.filePath) return {canceled: true}

    const filePath = choice.filePath
    const id = randomUUID()
    const name = path.basename(filePath)
    // The App Store sandbox grants access to the chosen file only, not to a neighbour in its folder.
    const partial = path.join(process.mas ? app.getPath('temp') : path.dirname(filePath), `.mediachips-${id}.part`)
    const controller = new AbortController()
    active.set(id, {controller, partial})

    const status: DeviceDownloadStatus = {id, source: request.source, createdAt: new Date().toISOString(), name, filePath, state: 'running', received: 0, total: null}
    const send = (patch: Partial<DeviceDownloadStatus> = {}) => {
      Object.assign(status, patch)
      if (!event.sender.isDestroyed()) event.sender.send('deviceDownload:status', {...status})
    }
    send()
    let lastSent = 0
    void downloadToFile({
      url,
      token: typeof request.token === 'string' ? request.token : undefined,
      filePath,
      partial,
      signal: controller.signal,
      fetchFile: (target, init) => net.fetch(target, init),
      onProgress(received, total) {
        const now = Date.now()
        if (now - lastSent < PROGRESS_INTERVAL_MS) return
        lastSent = now
        send({received, total})
      },
    }).then(
      received => send({state: 'completed', received, total: received}),
      (error: unknown) => {
        if (controller.signal.aborted) { send({state: 'cancelled'}); return }
        // The message can contain the address; the code is enough for the log.
        const code = downloadErrorCode(error)
        console.warn(`[download] Saving a file failed: ${code}`)
        send({state: 'failed', error: code})
      },
    ).finally(() => { active.delete(id) })
    return {id}
  })

  ipcMain.handle('deviceDownload:cancel', (_event: IpcMainInvokeEvent, id: string) => {
    const download = active.get(id)
    download?.controller.abort()
    return Boolean(download)
  })

  // Async cleanup does not run while the process exits.
  app.on('will-quit', () => {
    for (const {controller, partial} of active.values()) {
      controller.abort()
      try { fs.rmSync(partial, {force: true}) } catch { /* nothing more can be done on exit */ }
    }
  })
}
