import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {
  createSidebarPeek,
  SIDEBAR_PEEK_CLOSE_DELAY,
  SIDEBAR_PEEK_EDGE_OPEN_DELAY,
  SIDEBAR_PEEK_OPEN_DELAY,
} from '@/composable/useSidebarPeek'

describe('createSidebarPeek', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  it('opens after resting on the toggle, not on a pass-by', () => {
    const peek = createSidebarPeek({isHeld: () => false})

    peek.enter('toggle')
    vi.advanceTimersByTime(SIDEBAR_PEEK_OPEN_DELAY - 1)
    peek.leave('toggle')
    vi.advanceTimersByTime(SIDEBAR_PEEK_OPEN_DELAY)
    expect(peek.open.value).toBe(false)

    peek.enter('toggle')
    vi.advanceTimersByTime(SIDEBAR_PEEK_OPEN_DELAY)
    expect(peek.open.value).toBe(true)
  })

  it('stays open while the pointer moves from the toggle into the sidebar', () => {
    const peek = createSidebarPeek({isHeld: () => false})
    peek.enter('toggle')
    vi.advanceTimersByTime(SIDEBAR_PEEK_OPEN_DELAY)

    peek.leave('toggle')
    vi.advanceTimersByTime(SIDEBAR_PEEK_CLOSE_DELAY - 1)
    peek.enter('drawer')
    vi.advanceTimersByTime(SIDEBAR_PEEK_CLOSE_DELAY * 2)
    expect(peek.open.value).toBe(true)
  })

  it('hides a moment after the pointer leaves everything', () => {
    const peek = createSidebarPeek({isHeld: () => false})
    peek.enter('toggle')
    vi.advanceTimersByTime(SIDEBAR_PEEK_OPEN_DELAY)
    peek.enter('drawer')
    peek.leave('toggle')
    peek.leave('drawer')

    vi.advanceTimersByTime(SIDEBAR_PEEK_CLOSE_DELAY - 1)
    expect(peek.open.value).toBe(true)
    vi.advanceTimersByTime(1)
    expect(peek.open.value).toBe(false)
  })

  it('waits for a menu opened from the sidebar to close', () => {
    let menuOpen = true
    const peek = createSidebarPeek({isHeld: () => menuOpen})
    peek.enter('drawer')
    vi.advanceTimersByTime(SIDEBAR_PEEK_OPEN_DELAY)
    peek.leave('drawer')

    vi.advanceTimersByTime(SIDEBAR_PEEK_CLOSE_DELAY * 3)
    expect(peek.open.value).toBe(true)

    menuOpen = false
    vi.advanceTimersByTime(SIDEBAR_PEEK_CLOSE_DELAY)
    expect(peek.open.value).toBe(false)
  })

  it('closes at once and forgets hovers when the sidebar is pinned or hidden again', () => {
    const peek = createSidebarPeek({isHeld: () => false})
    peek.enter('drawer')
    vi.advanceTimersByTime(SIDEBAR_PEEK_OPEN_DELAY)

    peek.close()
    expect(peek.open.value).toBe(false)

    // The drawer's own leave after close must not reopen it, and a new hover still works.
    peek.leave('drawer')
    vi.advanceTimersByTime(SIDEBAR_PEEK_CLOSE_DELAY)
    expect(peek.open.value).toBe(false)
    peek.enter('toggle')
    vi.advanceTimersByTime(SIDEBAR_PEEK_OPEN_DELAY)
    expect(peek.open.value).toBe(true)
  })

  it('after hiding ignores the toggle under the pointer until the pointer has been elsewhere', () => {
    let moveListener: ((target: EventTarget | null) => void) | null = null
    const onToggle = {} as EventTarget
    const elsewhere = {} as EventTarget
    const peek = createSidebarPeek({
      isHeld: () => false,
      isTrigger: (target) => target === onToggle,
      onPointerMove: (listener) => {
        moveListener = listener
        return () => {
          moveListener = null
        }
      },
    })

    peek.close({suppressHover: true})
    peek.enter('toggle')
    moveListener!(onToggle)
    vi.advanceTimersByTime(SIDEBAR_PEEK_OPEN_DELAY * 3)
    expect(peek.open.value).toBe(false)

    peek.leave('toggle')
    moveListener!(elsewhere)
    expect(moveListener).toBeNull()

    peek.enter('toggle')
    vi.advanceTimersByTime(SIDEBAR_PEEK_OPEN_DELAY)
    expect(peek.open.value).toBe(true)
  })

  it('opens from the left edge of the window after a longer rest', () => {
    const peek = createSidebarPeek({isHeld: () => false})

    peek.enter('edge')
    vi.advanceTimersByTime(SIDEBAR_PEEK_EDGE_OPEN_DELAY - 1)
    expect(peek.open.value).toBe(false)
    vi.advanceTimersByTime(1)
    expect(peek.open.value).toBe(true)

    // The sidebar slides out over the strip: the pointer passes from the edge into it.
    peek.leave('edge')
    peek.enter('drawer')
    vi.advanceTimersByTime(SIDEBAR_PEEK_CLOSE_DELAY * 2)
    expect(peek.open.value).toBe(true)
  })

  it('does not open when the pointer only passes the left edge', () => {
    const peek = createSidebarPeek({isHeld: () => false})
    peek.enter('edge')
    vi.advanceTimersByTime(SIDEBAR_PEEK_EDGE_OPEN_DELAY - 1)
    peek.leave('edge')
    vi.advanceTimersByTime(SIDEBAR_PEEK_EDGE_OPEN_DELAY)
    expect(peek.open.value).toBe(false)
  })
})
