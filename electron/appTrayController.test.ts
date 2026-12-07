/**
 * @vitest-environment node
 */
import {describe, expect, it, vi} from 'vitest'
import {Tray, Menu} from 'electron'
import {createAppTrayController} from './appTray'

vi.mock('electron', () => ({
  app: {},
  ipcMain: {},
  Menu: {buildFromTemplate: vi.fn(template => ({template}))},
  Tray: vi.fn(function () {
    return {setToolTip: vi.fn(), setContextMenu: vi.fn(), on: vi.fn(), destroy: vi.fn()}
  }),
  nativeImage: {createFromPath: vi.fn(() => ({isEmpty: () => true}))},
  nativeTheme: {},
}))

describe('macOS tray controller', () => {
  it('attaches a native status-item menu without manual click handlers or window activation', () => {
    const showMainWindow = vi.fn()
    const getMainWindow = vi.fn(() => null)
    const controller = createAppTrayController({
      platform: 'darwin',
      getMainWindow,
      showMainWindow,
      sendMenuAction: vi.fn(),
      onLock: vi.fn(),
      quitApp: vi.fn(),
      setIsQuitting: vi.fn(),
      getAppRoot: () => '/missing-tray-test-assets',
    })

    expect(controller.createTray()).toBe(true)
    const tray = vi.mocked(Tray).mock.results[0].value
    expect(tray.setContextMenu).toHaveBeenCalledWith(vi.mocked(Menu.buildFromTemplate).mock.results[0].value)
    expect(tray.on).not.toHaveBeenCalled()
    expect(showMainWindow).not.toHaveBeenCalled()
    expect(getMainWindow).not.toHaveBeenCalled()
    controller.destroyTray()
    expect(tray.destroy).toHaveBeenCalledOnce()
  })
})
