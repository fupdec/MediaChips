import {expect, it, vi} from 'vitest'
import {requiresManualInstall} from './autoUpdater'

vi.mock('electron', () => ({app: {}, autoUpdater: {}, ipcMain: {}, shell: {}}))
vi.mock('electron-updater', () => ({autoUpdater: {}}))

it('keeps Windows manual even with the macOS override', () => {
  const platform = Object.getOwnPropertyDescriptor(process, 'platform')!
  try {
    Object.defineProperty(process, 'platform', {value: 'win32'})
    vi.stubEnv('MEDIA_CHIPS_MAC_AUTO_INSTALL', '1')
    expect(requiresManualInstall()).toBe(true)
  } finally {
    Object.defineProperty(process, 'platform', platform)
    vi.unstubAllEnvs()
  }
})
