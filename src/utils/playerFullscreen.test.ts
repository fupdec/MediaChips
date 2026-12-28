import {describe, expect, it, vi} from 'vitest'
import {togglePlayerFullscreen} from './playerFullscreen'

function setup(initial: boolean) {
  let fullscreen = initial
  return {
    isFullscreen: () => fullscreen,
    setFullscreen: (value: boolean) => { fullscreen = value },
    enter: vi.fn(async () => {}),
    exit: vi.fn(async () => {}),
  }
}

describe('player fullscreen toggle', () => {
  it('stays windowed when the exit event resets the flag before the exit resolves', async () => {
    const deps = setup(true)
    deps.exit.mockImplementation(async () => { deps.setFullscreen(false) })
    await togglePlayerFullscreen(deps)
    expect(deps.isFullscreen()).toBe(false)
  })

  it('marks the player fullscreen right away when entering', async () => {
    const deps = setup(false)
    const done = togglePlayerFullscreen(deps)
    expect(deps.isFullscreen()).toBe(true)
    await done
    expect(deps.isFullscreen()).toBe(true)
  })

  it('goes back to windowed when fullscreen is refused', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
    const deps = setup(false)
    deps.enter.mockRejectedValue(new Error('denied'))
    await togglePlayerFullscreen(deps)
    expect(deps.isFullscreen()).toBe(false)
    warn.mockRestore()
  })
})
