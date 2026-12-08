import {onBeforeUnmount, watch, type Ref} from 'vue'

type Point = {x: number; y: number}

/** OS cursor fallback for transparent mpv surfaces that can miss DOM mousemove events. */
export function useNativePlayerPointer(active: Ref<boolean>, onMove: (point: Point) => void) {
  const stop = watch(active, (enabled, _previous, onCleanup) => {
    const read = window.mpvAPI?.getPointer
    if (!enabled || !read) return
    let cancelled = false
    let pending = false
    let previous: Point | null = null
    const timer = window.setInterval(async () => {
      if (pending) return
      pending = true
      try {
        const point = await read()
        if (cancelled) return
        // Reveal on entry, then only on movement: a stationary cursor must not keep
        // reviving chrome. Re-entering the player also counts as pointer activity.
        if (point && (!previous || point.x !== previous.x || point.y !== previous.y)) {
          onMove(point)
        }
        previous = point
      } catch {
        // Teardown / an older Electron bridge must not break playback.
      } finally {
        pending = false
      }
    }, 100)
    onCleanup(() => {
      cancelled = true
      window.clearInterval(timer)
    })
  }, {immediate: true})
  onBeforeUnmount(stop)
}
