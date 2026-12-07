import {afterEach, describe, expect, it, vi} from 'vitest'
import {installTauriMpvApi} from '@/services/tauriMpv'
import {TAURI_SHELL_EVENT} from '@/services/tauriShell'

function mockTauri(invoke = vi.fn().mockResolvedValue(undefined)) {
  ;(window as unknown as {__TAURI_INTERNALS__?: {invoke: typeof invoke}}).__TAURI_INTERNALS__ = {
    invoke,
  }
  return invoke
}

describe('tauriMpv', () => {
  afterEach(() => {
    delete window.mpvAPI
    delete (window as unknown as {__TAURI_INTERNALS__?: unknown}).__TAURI_INTERNALS__
  })

  it('does nothing outside Tauri', () => {
    installTauriMpvApi()
    expect(window.mpvAPI).toBeUndefined()
  })

  it('installs window.mpvAPI that invokes snake_case commands', async () => {
    const invoke = mockTauri(vi.fn().mockResolvedValue({available: true, supported: true}))
    installTauriMpvApi()
    expect(window.mpvAPI).toBeDefined()

    await window.mpvAPI!.availability()
    expect(invoke).toHaveBeenCalledWith('mpv_availability', {})

    await window.mpvAPI!.init({above: true})
    expect(invoke).toHaveBeenCalledWith('mpv_init', {options: {above: true}})

    await window.mpvAPI!.command(['seek', '10', 'absolute'])
    expect(invoke).toHaveBeenCalledWith('mpv_command', {command: ['seek', '10', 'absolute']})

    await window.mpvAPI!.setProperty('pause', true)
    expect(invoke).toHaveBeenCalledWith('mpv_set_property', {name: 'pause', value: true})

    window.mpvAPI!.setRect({x: 1, y: 2, w: 3, h: 4})
    expect(invoke).toHaveBeenCalledWith('mpv_rect', {rect: {x: 1, y: 2, w: 3, h: 4}})
  })

  it('forwards mpv:event JSON through onEvent', async () => {
    mockTauri()
    installTauriMpvApi()
    const seen: Record<string, unknown>[] = []
    const stop = window.mpvAPI!.onEvent((event) => {
      seen.push(event)
    })

    window.dispatchEvent(new CustomEvent(TAURI_SHELL_EVENT, {
      detail: {channel: 'mpv:event', args: ['{"event":"file-loaded"}']},
    }))
    expect(seen).toEqual([{event: 'file-loaded'}])

    stop()
    window.dispatchEvent(new CustomEvent(TAURI_SHELL_EVENT, {
      detail: {channel: 'mpv:event', args: ['{"event":"seek"}']},
    }))
    expect(seen).toHaveLength(1)
  })
})
