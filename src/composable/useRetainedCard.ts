import {computed, nextTick, onScopeDispose, ref, watch, type Ref} from 'vue'
import {getMainScrollEl} from '@/utils/mainScroll'

type CardObserver = {
  intersection: IntersectionObserver
  resize: ResizeObserver
  cards: Map<Element, {visibility: (entry: IntersectionObserverEntry) => void; resize: (entry: ResizeObserverEntry) => void}>
}

const observers = new Map<Element | null, CardObserver>()

function getObserver(root: Element | null): CardObserver {
  const existing = observers.get(root)
  if (existing) return existing
  const cards: CardObserver['cards'] = new Map()
  const pool: CardObserver = {
    cards,
    intersection: new IntersectionObserver(entries => {
      for (const entry of entries) cards.get(entry.target)?.visibility(entry)
    }, {root, rootMargin: '1600px 0px', threshold: 0}),
    resize: new ResizeObserver(entries => {
      for (const entry of entries) cards.get(entry.target)?.resize(entry)
    }),
  }
  observers.set(root, pool)
  return pool
}

/** Media on the regular RetainedItem path (standard / timeline / list / lean below virtual). Tags stay off. */
export function shouldRetainDistantCards(itemsType: string): boolean {
  return itemsType === 'media'
}

/** Keep real layout boxes, but release distant card components and their effects. */
export function useRetainedCard(
  element: Ref<HTMLElement | null>,
  enabled: Readonly<Ref<boolean>>,
  layoutKey: Readonly<Ref<unknown>> = ref(0),
) {
  const mounted = ref(true)
  const height = ref(0)
  const dragging = ref(false)
  let nearby = true
  let width = 0
  let release: (() => void) | undefined
  let eviction: ReturnType<typeof setTimeout> | undefined
  let disposed = false

  const cancelEviction = () => {
    clearTimeout(eviction)
    eviction = undefined
  }

  const suspend = () => {
    const el = element.value
    if (!enabled.value || nearby || !el || !height.value || dragging.value) return
    // Do not destroy a focused control or an open menu while scrolling by keyboard.
    if (el.contains(document.activeElement) || el.querySelector('[aria-expanded="true"], .item--context-target, .big-preview')) return
    mounted.value = false
  }

  const scheduleEviction = () => {
    if (disposed || nearby || !mounted.value || eviction != null) return
    // Let progressive rows, fonts and newly mounted metadata settle before freezing their height.
    eviction = setTimeout(() => {
      eviction = undefined
      if (document.fonts?.status === 'loading') {
        void document.fonts.ready.then(scheduleEviction)
        return
      }
      suspend()
    }, 500)
  }

  watch([element, enabled, layoutKey], ([el, active]) => {
    release?.()
    cancelEviction()
    release = undefined
    mounted.value = true
    nearby = true
    height.value = 0
    width = 0
    if (!el || !active || typeof IntersectionObserver === 'undefined' || typeof ResizeObserver === 'undefined') return
    const root = getMainScrollEl()
    const pool = getObserver(root)
    pool.cards.set(el, {
      visibility(entry) {
        nearby = entry.isIntersecting
        if (nearby) {
          cancelEviction()
          mounted.value = true
        }
        else {
          // IO supplies the actual stretched row height without a synchronous layout read.
          if (entry.boundingClientRect.height > 0) height.value = entry.boundingClientRect.height
          scheduleEviction()
        }
      },
      resize(entry) {
        const nextWidth = entry.contentRect.width
        const changedWidth = width > 0 && Math.abs(width - nextWidth) > 0.5
        width = nextWidth
        // A different width can wrap metadata differently: measure the real card again.
        if (changedWidth && !mounted.value) {
          mounted.value = true
          void nextTick(() => {
            if (!pool.cards.has(el) || !mounted.value) return
            height.value = el.getBoundingClientRect().height
            scheduleEviction()
          })
          return
        }
        const nextHeight = entry.borderBoxSize?.[0]?.blockSize ?? entry.contentRect.height
        if (nextHeight > 0) height.value = nextHeight
        if (mounted.value) scheduleEviction()
      },
    })
    pool.intersection.observe(el)
    pool.resize.observe(el)
    release = () => {
      pool.intersection.unobserve(el)
      pool.resize.unobserve(el)
      pool.cards.delete(el)
      if (!pool.cards.size) {
        pool.intersection.disconnect()
        pool.resize.disconnect()
        observers.delete(root)
      }
    }
  }, {flush: 'post', immediate: true})

  onScopeDispose(() => {
    disposed = true
    cancelEviction()
    release?.()
  })

  return {
    mounted,
    // min-height still lets a later card stretch an incomplete flex row to its real height.
    placeholderStyle: computed(() => mounted.value ? undefined : {minHeight: `${height.value}px`}),
    onFocusout: scheduleEviction,
    onDragstart: () => { dragging.value = true },
    onDragend: () => {
      dragging.value = false
      scheduleEviction()
    },
  }
}
