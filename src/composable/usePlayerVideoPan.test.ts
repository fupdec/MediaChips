import {createPinia, setActivePinia} from 'pinia'
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {effectScope, nextTick, ref, shallowRef, type EffectScope} from 'vue'
import {usePlayerStore} from '@/stores/player'
import {usePlayerVideoGeometry} from './usePlayerVideoGeometry'
import {usePlayerVideoPan} from './usePlayerVideoPan'
import type {MediaItem} from '@/types/stores'

vi.mock('vue', async importOriginal => ({...await importOriginal<typeof import('vue')>(), onBeforeUnmount: vi.fn()}))

/** jsdom has no PointerEvent with coordinates. */
const pointer = (type: string, x: number, y: number, extra: Record<string, unknown> = {}) =>
  Object.assign(new Event(type), {pointerId: 1, pointerType: 'mouse', button: 0, clientX: x, clientY: y, ...extra}) as unknown as PointerEvent

describe('moving the picture', () => {
  let player: ReturnType<typeof usePlayerStore>
  let pan: ReturnType<typeof usePlayerVideoPan>
  beforeEach(() => {
    setActivePinia(createPinia())
    player = usePlayerStore()
    pan = usePlayerVideoPan(player, ref({width: 1600, height: 900}))
  })
  const drag = (dx: number, dy: number, extra = {}) => {
    pan.onPointerDown(pointer('pointerdown', 500, 500, extra))
    window.dispatchEvent(pointer('pointermove', 500 + dx, 500 + dy, extra) as unknown as Event)
    window.dispatchEvent(pointer('pointerup', 500 + dx, 500 + dy, extra) as unknown as Event)
  }

  it('turns a VR view at 100% zoom and swallows the click after the drag', () => {
    player.vrMode = '180-sbs'
    drag(-100, 50)
    expect(player.vrYaw).toBeCloseTo(10)
    expect(player.vrPitch).toBeCloseTo(5)
    expect([player.panX, player.panY]).toEqual([0, 0])
    const click = {preventDefault: vi.fn(), stopPropagation: vi.fn()} as unknown as MouseEvent
    pan.onClickCapture(click)
    expect(click.stopPropagation).toHaveBeenCalledOnce()
  })

  it('leaves a plain click and a flat video at 100% alone', () => {
    player.vrMode = '180-sbs'
    drag(2, 1)
    expect(player.vrYaw).toBe(0)
    const click = {preventDefault: vi.fn(), stopPropagation: vi.fn()} as unknown as MouseEvent
    pan.onClickCapture(click)
    expect(click.stopPropagation).not.toHaveBeenCalled()

    player.vrMode = 'off'
    drag(-100, 50)
    expect([player.vrYaw, player.panX]).toEqual([0, 0])
  })

  it('turns with one finger and zooms with two', () => {
    player.vrMode = '360-mono'
    drag(-100, 0, {pointerType: 'touch'})
    expect(player.vrYaw).toBeCloseTo(10)

    pan.onPointerDown(pointer('pointerdown', 400, 400, {pointerType: 'touch', pointerId: 1}))
    pan.onPointerDown(pointer('pointerdown', 500, 400, {pointerType: 'touch', pointerId: 2}))
    window.dispatchEvent(pointer('pointermove', 600, 400, {pointerType: 'touch', pointerId: 2}) as unknown as Event)
    expect(player.zoom).toBe(2)
    expect([player.panX, player.panY]).toEqual([0, 0])
    for (const pointerId of [1, 2]) window.dispatchEvent(pointer('pointerup', 0, 0, {pointerType: 'touch', pointerId}) as unknown as Event)
  })
})

describe('remembering the VR mode', () => {
  let scope: EffectScope
  beforeEach(() => {
    localStorage.clear()
    setActivePinia(createPinia())
    scope = effectScope()
  })
  afterEach(() => scope.stop())

  it('restores it per file and looks ahead at 100% zoom after a switch', async () => {
    const player = usePlayerStore()
    scope.run(() => usePlayerVideoGeometry(player, shallowRef(null)))
    player.media = {id: 5} as MediaItem
    await nextTick()
    player.setVrMode('180-tb')
    await nextTick()
    Object.assign(player, {vrYaw: 30, vrPitch: 5, zoom: 2})

    player.media = {id: 6} as MediaItem
    await nextTick()
    expect(player).toMatchObject({vrMode: 'off', vrYaw: 0, vrPitch: 0, zoom: 1})
    player.media = {id: 5} as MediaItem
    await nextTick()
    expect(player.vrMode).toBe('180-tb')
  })

  it('detects it from the name or metadata, but never against the user', async () => {
    const player = usePlayerStore()
    scope.run(() => usePlayerVideoGeometry(player, shallowRef(null)))
    const named = {id: 7, path: '/v/Title_180_LR.mp4'} as MediaItem
    player.media = named
    await nextTick()
    expect(player.vrMode).toBe('180-sbs')
    expect(localStorage.length).toBe(0)

    player.setVrMode('off')
    await nextTick()
    player.vrDetected = {id: 7, mode: '180-sbs'}
    await nextTick()
    expect(player.vrMode).toBe('off')

    player.media = {id: 8, path: '/v/plain.mp4'} as MediaItem
    await nextTick()
    expect(player.vrMode).toBe('off')
    player.vrDetected = {id: 8, mode: '360-tb'}
    await nextTick()
    expect(player.vrMode).toBe('360-tb')

    player.media = named
    await nextTick()
    expect(player.vrMode).toBe('off')
  })
})
