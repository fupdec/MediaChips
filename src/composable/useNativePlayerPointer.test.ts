import {createApp, nextTick, ref} from 'vue'
import {afterEach, describe, expect, it, vi} from 'vitest'
import type {MpvBridgeAPI} from '@shared/electron/window'
import {useNativePlayerPointer} from './useNativePlayerPointer'

describe('native pointer fallback for transparent mpv chrome', () => {
  let app: ReturnType<typeof createApp> | undefined
  const original = window.mpvAPI

  afterEach(() => {
    app?.unmount()
    app = undefined
    window.mpvAPI = original
    vi.useRealTimers()
  })

  function mount(read: NonNullable<MpvBridgeAPI['getPointer']>) {
    vi.useFakeTimers()
    window.mpvAPI = {getPointer: read} as MpvBridgeAPI
    const active = ref(false)
    const move = vi.fn()
    app = createApp({setup() {useNativePlayerPointer(active, move); return () => null}})
    app.mount(document.createElement('div'))
    return {active, move}
  }

  it('restores controls when the OS cursor moves without any DOM mouse event', async () => {
    const read = vi.fn().mockResolvedValue({x: 20, y: 30})
    const {active, move} = mount(read)
    await vi.advanceTimersByTimeAsync(200)
    expect(read).not.toHaveBeenCalled()
    active.value = true
    await nextTick()
    await vi.advanceTimersByTimeAsync(100)
    expect(move).toHaveBeenLastCalledWith({x: 20, y: 30})
    move.mockClear()
    await vi.advanceTimersByTimeAsync(3100)
    expect(move).not.toHaveBeenCalled()
    read.mockResolvedValue({x: 21, y: 30})
    await vi.advanceTimersByTimeAsync(100)
    expect(move).toHaveBeenCalledExactlyOnceWith({x: 21, y: 30})
    read.mockResolvedValue(null)
    await vi.advanceTimersByTimeAsync(100)
    read.mockResolvedValue({x: 21, y: 30})
    await vi.advanceTimersByTimeAsync(100)
    expect(move).toHaveBeenCalledTimes(2)
  })

  it('stops on fullscreen exit and discards an in-flight sample', async () => {
    let resolve!: (point: {x: number; y: number}) => void
    const read = vi.fn(() => new Promise<{x: number; y: number}>(done => {resolve = done}))
    const {active, move} = mount(read)
    active.value = true
    await nextTick()
    await vi.advanceTimersByTimeAsync(500)
    expect(read).toHaveBeenCalledTimes(1)
    active.value = false
    await nextTick()
    resolve({x: 10, y: 10})
    await vi.advanceTimersByTimeAsync(500)
    expect(read).toHaveBeenCalledTimes(1)
    expect(move).not.toHaveBeenCalled()
  })

  it('stops polling when the player surface unmounts', async () => {
    const read = vi.fn().mockResolvedValue(null)
    const {active} = mount(read)
    active.value = true
    await nextTick()
    await vi.advanceTimersByTimeAsync(100)
    app!.unmount()
    app = undefined
    await vi.advanceTimersByTimeAsync(500)
    expect(read).toHaveBeenCalledTimes(1)
  })
})
