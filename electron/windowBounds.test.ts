/**
 * @vitest-environment node
 */
import {describe, expect, it, vi} from 'vitest'
import {clampWindowBounds, createWindowBoundsPersistence, type WindowBoundsStore} from './windowBounds'

describe('clampWindowBounds', () => {
  const primary = {x: 0, y: 0, width: 1920, height: 1080}

  it('keeps bounds that intersect a display', () => {
    expect(clampWindowBounds(
      {x: 100, y: 80, width: 1280, height: 720},
      {
        getDisplays: () => [{workArea: primary}],
        getPrimaryWorkArea: () => primary,
      },
    )).toEqual({x: 100, y: 80, width: 1280, height: 720})
  })

  it('recenters when bounds are off-screen or non-finite', () => {
    expect(clampWindowBounds(
      {x: Number.NaN, y: Number.NaN, width: 800, height: 600},
      {
        getDisplays: () => [{workArea: primary}],
        getPrimaryWorkArea: () => primary,
      },
    )).toEqual({
      x: Math.round((1920 - 800) / 2),
      y: Math.round((1080 - 600) / 2),
      width: 800,
      height: 600,
    })
  })

  it('enforces minimum width/height', () => {
    const result = clampWindowBounds(
      {x: 10, y: 10, width: 50, height: 20},
      {
        getDisplays: () => [{workArea: primary}],
        getPrimaryWorkArea: () => primary,
      },
    )
    expect(result.width).toBe(400)
    expect(result.height).toBe(300)
  })
})

describe('createWindowBoundsPersistence', () => {
  const normal = {x: 10, y: 20, width: 800, height: 600}

  function setup(state: {maximized?: boolean; fullScreen?: boolean; minimized?: boolean} = {}) {
    const store: WindowBoundsStore = {player: {maximized: true}}
    const saveConfig = vi.fn()
    const persistence = createWindowBoundsPersistence({
      getStore: () => store, getConfigPath: () => '/tmp/config.json', saveConfig,
    })
    const window = {
      isDestroyed: () => false,
      isMaximized: () => Boolean(state.maximized),
      isFullScreen: () => Boolean(state.fullScreen),
      isMinimized: () => Boolean(state.minimized),
      getNormalBounds: () => normal,
      getBounds: () => ({x: 0, y: 0, width: 1920, height: 1080}),
    }
    return {store, saveConfig, persistence, persist: () => persistence.persistWindowBounds('player', window as never)}
  }

  it.each([{fullScreen: true}, {minimized: true}])('keeps the normal size and the maximized state for %o', (state) => {
    const {store, persist} = setup(state)
    persist()
    expect(store.player).toEqual({...normal, maximized: true})
  })

  it('remembers that the window is no longer maximized', () => {
    const {store, persist} = setup()
    persist()
    expect(store.player).toEqual({...normal, maximized: false})
  })

  it('writes the config again on quit only when the bounds changed', () => {
    const {saveConfig, persistence, persist} = setup()
    persistence.flushWindowBounds()
    expect(saveConfig).not.toHaveBeenCalled()
    persist()
    persistence.flushWindowBounds()
    expect(saveConfig).toHaveBeenCalledTimes(2)
  })
})
