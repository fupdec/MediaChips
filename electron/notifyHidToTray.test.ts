import {describe, expect, it, vi} from 'vitest'
import {notifyHidToTray} from './notifyHidToTray'

describe('notifyHidToTray', () => {
  it('sends hid-to-tray when the window is alive', () => {
    const send = vi.fn()
    notifyHidToTray({
      isDestroyed: () => false,
      webContents: {send},
    } as never)
    expect(send).toHaveBeenCalledWith('hid-to-tray')
  })

  it('no-ops for a destroyed window', () => {
    const send = vi.fn()
    notifyHidToTray({
      isDestroyed: () => true,
      webContents: {send},
    } as never)
    expect(send).not.toHaveBeenCalled()
  })
})
