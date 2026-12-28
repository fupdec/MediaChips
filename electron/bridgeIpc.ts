import {ipcMain, type BrowserWindow, type IpcMainEvent} from 'electron'

/**
 * Relays main-process → renderer fan-out channels used by backend workers /
 * other windows to poke the Vue app state.
 */
export function registerBridgeIpc(deps: {
  getMainWindow: () => BrowserWindow | null
  getPlayerWindow: () => BrowserWindow | null
  closePlayer: () => void
  focusMainWindow: () => void
}) {
  const isSentBy = (event: IpcMainEvent, win: BrowserWindow | null) =>
    Boolean(win && !win.isDestroyed() && event.sender === win.webContents)
  // The separate player window edits and deletes media too, so its refreshes must reach the cards.
  const isFromAppWindow = (event: IpcMainEvent) =>
    isSentBy(event, deps.getMainWindow()) || isSentBy(event, deps.getPlayerWindow())

  ipcMain.on('getItemsFromDb', async (event: IpcMainEvent, data: unknown) => {
    if (!isFromAppWindow(event)) return
    deps.getMainWindow()?.webContents.send('getItemsFromDb', data)
  })
  ipcMain.on('updateVideoFrames', async (event: IpcMainEvent, id: unknown) => {
    if (!isFromAppWindow(event)) return
    deps.getMainWindow()?.webContents.send('updateVideoFrames', id)
  })
  ipcMain.on('removeEntitiesFromState', async (event: IpcMainEvent, data: unknown) => {
    if (!isFromAppWindow(event)) return
    deps.getMainWindow()?.webContents.send('removeEntitiesFromState', data)
  })

  ipcMain.on('playerMediaChange', (event: IpcMainEvent, data: unknown) => {
    if (!isSentBy(event, deps.getMainWindow())) return
    const player = deps.getPlayerWindow()
    if (player && !player.isDestroyed()) player.webContents.send('playerMediaChange', data)
  })

  // The library lives in the main window; the player window only asks for a card and steps aside.
  ipcMain.on('showInLibrary', (event: IpcMainEvent, data: unknown) => {
    const player = deps.getPlayerWindow()
    if (!player || !isSentBy(event, player)) return
    const main = deps.getMainWindow()
    if (!main || main.isDestroyed()) return

    main.webContents.send('showInLibrary', data)
    const switchToMain = () => {
      deps.closePlayer()
      deps.focusMainWindow()
    }
    if (player.isFullScreen()) {
      // Hiding a window that is still full screen leaves an empty black space on macOS.
      player.once('leave-full-screen', switchToMain)
      player.setFullScreen(false)
      return
    }
    switchToMain()
  })
}
