/**
 * @vitest-environment node
 */
import {describe, expect, it, vi} from 'vitest'
import {BrowserWindow, dialog, ipcMain} from 'electron'
import {parseExternalUrl, registerShellIpc} from './shellIpc'

vi.mock('electron', () => ({
  BrowserWindow: {fromWebContents: vi.fn(() => null)},
  dialog: {showOpenDialog: vi.fn(async () => ({canceled: true, filePaths: []}))},
  ipcMain: {handle: vi.fn()},
  shell: {},
}))

describe('parseExternalUrl', () => {
  it('accepts http(s) and mailto', () => {
    expect(parseExternalUrl('https://example.com/a')).toEqual({
      ok: true,
      url: 'https://example.com/a',
    })
    expect(parseExternalUrl('mailto:hi@example.com').ok).toBe(true)
  })

  it('rejects empty, invalid, and unsupported protocols', () => {
    expect(parseExternalUrl('')).toEqual({ok: false, error: 'URL is required'})
    expect(parseExternalUrl('not a url')).toEqual({ok: false, error: 'Invalid URL'})
    expect(parseExternalUrl('file:///tmp/x')).toEqual({ok: false, error: 'Unsupported URL protocol'})
  })
})

describe('showOpenDialog', () => {
  it.each([
    [{properties: ['openDirectory'], defaultPath: 'C:\\media\\to-be-sorted'}, {properties: ['openDirectory'], defaultPath: 'C:\\media\\to-be-sorted'}],
    [['openDirectory'], {properties: ['openDirectory']}],
    [{properties: ['openDirectory'], defaultPath: 42}, {properties: ['openDirectory']}],
  ])('passes the starting folder while preserving legacy options: %j', async (options, expected) => {
    vi.clearAllMocks()
    registerShellIpc()
    const handler = vi.mocked(ipcMain.handle).mock.calls.find(([channel]) => channel === 'showOpenDialog')![1]
    await handler({sender: {}} as any, options)
    expect(BrowserWindow.fromWebContents).toHaveBeenCalled()
    expect(dialog.showOpenDialog).toHaveBeenCalledWith(expected)
  })
})
