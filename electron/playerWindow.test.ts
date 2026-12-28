import {EventEmitter} from 'node:events'
import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import {ipcMain} from 'electron'
import {createPlayerWindowController} from './playerWindow'

vi.mock('electron', () => ({
  ipcMain: Object.assign(new EventEmitter(), {handle: vi.fn()}),
  BrowserWindow: class extends EventEmitter {
    webContents = Object.assign(new EventEmitter(), {send: vi.fn()})
    destroyed = false
    visible = false
    minimized = false
    fullScreen = false
    isDestroyed = () => this.destroyed
    isVisible = () => this.visible
    isMinimized = () => this.minimized
    isFullScreen = () => this.fullScreen
    setFullScreen = vi.fn()
    restore = vi.fn(() => { this.minimized = false })
    hide = vi.fn(() => { this.visible = false })
    show = vi.fn(() => { this.visible = true })
    focus = vi.fn()
    loadURL = vi.fn()
    destroy = vi.fn(() => {
      this.destroyed = true
      this.emit('closed')
    })
  },
}))
vi.mock('./navigationGuard', () => ({bindNavigationGuard: vi.fn()}))
vi.mock('./windowSystemInfo', () => ({bindWindowSystemInfo: vi.fn()}))
vi.mock('./captionDoubleClick', () => ({bindCaptionDoubleClick: vi.fn()}))
vi.mock('./roundedWindow', () => ({bindRoundedWindow: vi.fn()}))
vi.mock('./playerFrame', () => ({}))

type FakeWindow = EventEmitter & {
  webContents: EventEmitter & {send: ReturnType<typeof vi.fn>}
  visible: boolean
  minimized: boolean
  fullScreen: boolean
} & Record<'setFullScreen' | 'restore' | 'hide' | 'show' | 'destroy', ReturnType<typeof vi.fn>>

let quitting = false

function setup() {
  const controller = createPlayerWindowController({
    isWindows: false, getAppRoot: () => '.', getRendererUrl: () => 'http://localhost',
    readStoredWindowBounds: () => ({x: 0, y: 0, width: 800, height: 600}),
    bindWindowBoundsPersistence: vi.fn(), bindRendererLoadRetry: vi.fn(),
    sendConfigToWindow: vi.fn(), bindZoomChangedListener: vi.fn(),
    isPlayerMaximizedPreferred: () => false, isMainWindowRevealed: () => true,
    isQuitting: () => quitting,
  })
  controller.registerIpc()
  const open = (id: number) => ipcMain.emit('open-player', {}, {video: {id}})
  const getPlayer = () => controller.getWindow() as unknown as FakeWindow
  const ready = () => ipcMain.emit('player-ready', {sender: getPlayer().webContents})
  const played = (player: FakeWindow) => player.webContents.send.mock.calls
    .filter(([channel]) => channel === 'play-video').map(([, data]) => data.video.id)
  return {controller, open, ready, played, getPlayer}
}

/** A window that already plays a video. */
function setupPlaying() {
  const context = setup()
  context.open(1)
  const player = context.getPlayer()
  context.ready()
  return {...context, player}
}

beforeEach(() => {
  vi.useFakeTimers()
  quitting = false
})
afterEach(() => {
  ipcMain.removeAllListeners()
  vi.useRealTimers()
})

it('cancels a queued open on close and accepts the next request after player-ready', () => {
  const {controller, open, ready, played, getPlayer} = setup()
  open(1)
  const player = getPlayer()
  controller.closePlayer()
  ready()
  expect(player.show).not.toHaveBeenCalled()
  open(2)
  expect(played(player)).toEqual([2])
  expect(player.show).toHaveBeenCalledOnce()
})

it('hides the window on a system close and keeps it for the next video', () => {
  const {player, open, played, getPlayer} = setupPlaying()
  const event = {preventDefault: vi.fn()}
  player.emit('close', event)
  expect(event.preventDefault).toHaveBeenCalledOnce()
  expect(player.webContents.send).toHaveBeenCalledWith('stop-playing-video')
  expect(player.hide).toHaveBeenCalledOnce()
  open(2)
  expect(getPlayer()).toBe(player)
  expect(played(player)).toEqual([1, 2])
})

it('lets the window close while the app quits', () => {
  const {player} = setupPlaying()
  quitting = true
  const event = {preventDefault: vi.fn()}
  player.emit('close', event)
  expect(event.preventDefault).not.toHaveBeenCalled()
})

it('leaves full screen before hiding the window', () => {
  const {controller, player} = setupPlaying()
  player.fullScreen = true
  const onHidden = vi.fn()
  controller.closePlayer(onHidden)
  expect(player.setFullScreen).toHaveBeenCalledWith(false)
  expect(player.hide).not.toHaveBeenCalled()
  player.emit('leave-full-screen')
  expect(player.hide).toHaveBeenCalledOnce()
  expect(onHidden).toHaveBeenCalledOnce()
  vi.advanceTimersByTime(5000)
  expect(player.hide).toHaveBeenCalledOnce()
})

it('hides the window even when the end of full screen is never reported', () => {
  const {controller, player} = setupPlaying()
  player.fullScreen = true
  controller.closePlayer()
  vi.advanceTimersByTime(5000)
  expect(player.hide).toHaveBeenCalledOnce()
})

it('keeps the window when another video opens while it leaves full screen', () => {
  const {controller, player, open} = setupPlaying()
  player.fullScreen = true
  controller.closePlayer()
  open(2)
  player.emit('leave-full-screen')
  vi.advanceTimersByTime(5000)
  expect(player.hide).not.toHaveBeenCalled()
})

it('restores a minimized window for the next video', () => {
  const {player, open} = setupPlaying()
  player.minimized = true
  open(2)
  expect(player.restore).toHaveBeenCalledOnce()
})

it('holds the video while the page reloads, but not for navigation inside the page', () => {
  const {player, open, ready, played} = setupPlaying()
  player.webContents.emit('did-start-navigation', {isMainFrame: true, isSameDocument: true})
  open(2)
  expect(played(player)).toEqual([1, 2])
  player.webContents.emit('did-start-navigation', {isMainFrame: true, isSameDocument: false})
  open(3)
  expect(played(player)).toEqual([1, 2])
  ready()
  expect(played(player)).toEqual([1, 2, 3])
})

it('opens the next video in a new window after the page crashed', () => {
  const {player, open, ready, played, getPlayer} = setupPlaying()
  player.webContents.emit('render-process-gone')
  vi.runAllTicks()
  vi.advanceTimersByTime(1)
  expect(player.destroy).toHaveBeenCalledOnce()
  open(2)
  expect(getPlayer()).not.toBe(player)
  ready()
  expect(played(getPlayer())).toEqual([2])
})

it('tells the page whether its window is on the screen', () => {
  const {player} = setupPlaying()
  const last = () => player.webContents.send.mock.calls.map(([channel]) => channel)
    .filter(channel => channel === 'focus' || channel === 'blur').pop()
  expect(last()).toBe('focus')
  player.emit('minimize')
  expect(last()).toBe('blur')
  player.emit('restore')
  expect(last()).toBe('focus')
})
