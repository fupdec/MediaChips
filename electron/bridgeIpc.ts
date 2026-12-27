import {ipcMain, type BrowserWindow, type IpcMainEvent} from 'electron'

/**
 * Relays main-process → renderer fan-out channels used by backend workers /
 * other windows to poke the Vue app state.
 */
export function registerBridgeIpc(deps: {
  getMainWindow: () => BrowserWindow | null
}) {
  const relayFromMain = (event: IpcMainEvent) => {
    const main = deps.getMainWindow()
    return Boolean(main && !main.isDestroyed() && event.sender === main.webContents)
  }

  ipcMain.on('getItemsFromDb', async (event: IpcMainEvent, data: unknown) => {
    if (!relayFromMain(event)) return
    deps.getMainWindow()?.webContents.send('getItemsFromDb', data)
  })
  ipcMain.on('updateVideoFrames', async (event: IpcMainEvent, id: unknown) => {
    if (!relayFromMain(event)) return
    deps.getMainWindow()?.webContents.send('updateVideoFrames', id)
  })
  ipcMain.on('removeEntitiesFromState', async (event: IpcMainEvent, data: unknown) => {
    if (!relayFromMain(event)) return
    deps.getMainWindow()?.webContents.send('removeEntitiesFromState', data)
  })
}
