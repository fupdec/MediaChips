/**
 * @vitest-environment node
 */
import {beforeEach, describe, expect, it, vi} from 'vitest'
import {ipcMain} from 'electron'
import {registerBridgeIpc} from './bridgeIpc'

vi.mock('electron', () => ({ipcMain: {on: vi.fn()}}))

function createWindow(fullScreen = false) {
  return {
    webContents: {send: vi.fn()},
    isDestroyed: () => false,
    isFullScreen: () => fullScreen,
    setFullScreen: vi.fn(),
    once: vi.fn(),
  }
}

function setup(player = createWindow()) {
  const main = createWindow()
  const closePlayer = vi.fn()
  const focusMainWindow = vi.fn()
  registerBridgeIpc({
    getMainWindow: () => main as never,
    getPlayerWindow: () => player as never,
    closePlayer,
    focusMainWindow,
  })
  const deliver = (channel: string, sender: unknown, data: unknown) => {
    const handler = vi.mocked(ipcMain.on).mock.calls.find(([name]) => name === channel)![1]
    handler({sender} as never, data)
  }
  const request = (sender: unknown) => deliver('showInLibrary', sender, {id: 7})
  return {main, player, closePlayer, focusMainWindow, request, deliver}
}

beforeEach(() => vi.mocked(ipcMain.on).mockClear())

describe.each([
  ['getItemsFromDb', {ids: [7], type: 'media'}],
  ['updateVideoFrames', 7],
  ['removeEntitiesFromState', {ids: [7], type: 'media'}],
])('%s relay', (channel, data) => {
  it.each(['player', 'main'] as const)('passes refreshes from the %s window to the cards', (source) => {
    const windows = setup()
    windows.deliver(channel, windows[source].webContents, data)
    expect(windows.main.webContents.send).toHaveBeenCalledWith(channel, data)
  })

  it('ignores any other sender', () => {
    const {main, deliver} = setup()
    deliver(channel, {}, data)
    expect(main.webContents.send).not.toHaveBeenCalled()
  })
})

describe('showInLibrary relay', () => {
  it('sends the card to the main window and swaps the windows', () => {
    const {main, player, closePlayer, focusMainWindow, request} = setup()
    request(player.webContents)

    expect(main.webContents.send).toHaveBeenCalledWith('showInLibrary', {id: 7})
    expect(closePlayer).toHaveBeenCalledOnce()
    expect(focusMainWindow).toHaveBeenCalledOnce()
  })

  it('leaves full screen before hiding the player', () => {
    const {player, closePlayer, focusMainWindow, request} = setup(createWindow(true))
    request(player.webContents)

    expect(player.setFullScreen).toHaveBeenCalledWith(false)
    expect(closePlayer).not.toHaveBeenCalled()

    const [event, listener] = player.once.mock.calls[0]
    expect(event).toBe('leave-full-screen')
    listener()
    expect(closePlayer).toHaveBeenCalledOnce()
    expect(focusMainWindow).toHaveBeenCalledOnce()
  })

  it('ignores senders other than the player window', () => {
    const {main, closePlayer, request} = setup()
    request({})

    expect(main.webContents.send).not.toHaveBeenCalled()
    expect(closePlayer).not.toHaveBeenCalled()
  })
})

it('only forwards library edits from the main window to the player', () => {
  const {main, player, deliver} = setup()
  const change = {kind: 'patch', id: 7, patch: {rating: 4}}
  for (const sender of [player.webContents, {}, main.webContents]) deliver('playerMediaChange', sender, change)
  expect(player.webContents.send).toHaveBeenCalledExactlyOnceWith('playerMediaChange', change)
  expect(main.webContents.send).not.toHaveBeenCalled()
})
