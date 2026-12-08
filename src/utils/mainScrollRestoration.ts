import type {Router} from 'vue-router'
import {getMainScrollEl, scrollMainTo} from '@/utils/mainScroll'

const positions = new Map<string, number>()

const SETTLE_MS = 1800
const SETTLE_INTERVAL_MS = 50

export function historyScrollKey(path: string, position = readHistoryPosition()): string {
  return `${position}:${path}`
}

function readHistoryPosition(): number {
  const state = window.history.state as {position?: unknown} | null
  return typeof state?.position === 'number' ? state.position : 0
}

export function readMainScrollTop(): number {
  const el = getMainScrollEl()
  return el instanceof HTMLElement ? el.scrollTop : window.scrollY
}

export function saveMainScrollPosition(path: string, top = readMainScrollTop()): void {
  if (!path) return
  positions.set(historyScrollKey(path), Math.max(0, top))
}

export function peekMainScrollPosition(path: string): number | undefined {
  return positions.get(historyScrollKey(path))
}

/** Test helper — clears saved positions between cases. */
export function clearMainScrollPositions(): void {
  positions.clear()
}

function applyMainScrollTop(top: number): void {
  scrollMainTo({top: Math.max(0, top), behavior: 'auto'})
}

/**
 * Keep re-applying the restored top while late list content grows the scroller.
 * Stops early if the user scrolls away or the target is reachable.
 */
export function settleMainScrollTop(
  top: number,
  options: {
    timeoutMs?: number
    intervalMs?: number
    now?: () => number
    readTop?: () => number
    applyTop?: (value: number) => void
    canScrollTo?: (value: number) => boolean
  } = {},
): {cancel: () => void} {
  const timeoutMs = options.timeoutMs ?? SETTLE_MS
  const intervalMs = options.intervalMs ?? SETTLE_INTERVAL_MS
  const now = options.now ?? (() => Date.now())
  const readTop = options.readTop ?? readMainScrollTop
  const applyTop = options.applyTop ?? applyMainScrollTop
  const canScrollTo = options.canScrollTo ?? ((value) => {
    const el = getMainScrollEl()
    if (!(el instanceof HTMLElement)) return value <= 0
    return el.scrollHeight - el.clientHeight >= value - 1
  })

  const startedAt = now()
  let cancelled = false
  let timer: ReturnType<typeof setTimeout> | null = null
  const startTop = readTop()

  const tick = () => {
    if (cancelled) return
    const current = readTop()
    // User moved the scroller — stop fighting them.
    if (Math.abs(current - startTop) > 8 && Math.abs(current - top) > 8) {
      cancelled = true
      return
    }

    applyTop(top)

    if (canScrollTo(top) && Math.abs(readTop() - top) <= 2) {
      cancelled = true
      return
    }

    if (now() - startedAt >= timeoutMs) {
      cancelled = true
      return
    }

    timer = setTimeout(tick, intervalMs)
  }

  applyTop(top)
  timer = setTimeout(tick, intervalMs)

  return {
    cancel: () => {
      cancelled = true
      if (timer != null) clearTimeout(timer)
      timer = null
    },
  }
}

let activeSettle: {cancel: () => void} | null = null

export function installMainScrollRestoration(router: Router): void {
  router.beforeEach((_to, from) => {
    if (!from.matched.length) return
    saveMainScrollPosition(from.fullPath)
  })

  router.options.scrollBehavior = (to, from, savedPosition) => {
    activeSettle?.cancel()
    activeSettle = null

    return new Promise((resolve) => {
      requestAnimationFrame(() => {
        if (savedPosition != null) {
          const top = peekMainScrollPosition(to.fullPath) ?? 0
          activeSettle = settleMainScrollTop(top)
        } else if (to.path !== from.path) {
          applyMainScrollTop(0)
        }
        resolve(false)
      })
    })
  }
}
