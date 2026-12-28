import {EventEmitter} from 'node:events'
import {expect, it, vi} from 'vitest'
import {ipcMain} from 'electron'
import {createPlayerWindowController} from './playerWindow'

vi.mock('electron', () => ({
  ipcMain: Object.assign(new EventEmitter(), {handle: vi.fn()}),
  BrowserWindow: class extends EventEmitter {
    webContents = Object.assign(new EventEmitter(), {send: vi.fn()})
    isDestroyed = () => false
    hide = vi.fn()
    loadURL = vi.fn()
    isVisible = () => false
    show = vi.fn()
    focus = vi.fn()
  },
}))
vi.mock('./navigationGuard', () => ({bindNavigationGuard: vi.fn()}))
vi.mock('./windowSystemInfo', () => ({bindWindowSystemInfo: vi.fn()}))
vi.mock('./captionDoubleClick', () => ({bindCaptionDoubleClick: vi.fn()}))
vi.mock('./roundedWindow', () => ({bindRoundedWindow: vi.fn()}))
vi.mock('./playerFrame', () => ({}))

it('cancels a queued open on close and accepts the next request after player-ready', () => {
  const controller = createPlayerWindowController({
    isWindows: false, getAppRoot: () => '.', getRendererUrl: () => 'http://localhost',
    readStoredWindowBounds: () => ({x: 0, y: 0, width: 800, height: 600}),
    bindWindowBoundsPersistence: vi.fn(), bindRendererLoadRetry: vi.fn(),
    sendConfigToWindow: vi.fn(), bindZoomChangedListener: vi.fn(),
    isPlayerMaximizedPreferred: () => false, isMainWindowRevealed: () => true,
  })
  controller.registerIpc()
  ipcMain.emit('open-player', {}, {video: {id: 1}})
  const player = controller.getWindow()!
  controller.closePlayer()
  ipcMain.emit('player-ready', {sender: player.webContents})
  expect(player.show).not.toHaveBeenCalled()
  ipcMain.emit('open-player', {}, {video: {id: 2}})
  expect(player.webContents.send).toHaveBeenLastCalledWith('play-video', {video: {id: 2}})
  expect(player.show).toHaveBeenCalledOnce()
})
