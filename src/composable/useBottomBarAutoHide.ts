import {onBeforeUnmount, onMounted, ref, toValue, watch, type MaybeRefOrGetter} from 'vue'
import {useRoute} from 'vue-router'
import {useDisplay} from 'vuetify'
import {getMainScrollEl} from '@/utils/mainScroll'
import {isPlayerUiActive} from '@/utils/playerShellState'
import {
  emptyBottomBarScrollState,
  nextBottomBarScrollState,
  type BottomBarScrollState,
} from '@/utils/bottomBarScroll'

/** Phone bars hide on the way down and return on the way up; `keepVisible` (an open menu, selection) holds them. */
export function useBottomBarAutoHide(keepVisible: MaybeRefOrGetter<boolean>) {
  const route = useRoute()
  const {mobile} = useDisplay()
  const hidden = ref(false)
  let state: BottomBarScrollState = emptyBottomBarScrollState()
  let scrollEl: Element | null = null
  let userScrollUntil = 0
  let keyboardFocus = false

  const apply = (next: BottomBarScrollState) => {
    state = next
    hidden.value = mobile.value ? next.hidden : false
  }

  const reveal = () => {
    apply({...state, hidden: false, downTravel: 0, upTravel: 0})
  }

  // The shell can mount before .main-scroll exists, and replace it on unlock.
  const markUserScroll = (event: Event) => {
    if (!mobile.value || !(event.target instanceof Element) || isPlayerUiActive.value) return
    const main = getMainScrollEl()
    if (!main?.contains(event.target)) return
    if (main !== scrollEl) {
      scrollEl = main
      state = emptyBottomBarScrollState(main.scrollTop)
    }
    userScrollUntil = Date.now() + 180
  }

  const onScroll = (event: Event) => {
    if (!scrollEl || event.target !== scrollEl || isPlayerUiActive.value) return
    // Keep momentum scrolling in the same gesture until the scroll events stop.
    if (Date.now() <= userScrollUntil) userScrollUntil = Date.now() + 180
    apply(nextBottomBarScrollState(state, {
      scrollTop: scrollEl.scrollTop,
      scrollHeight: scrollEl.scrollHeight,
      clientHeight: scrollEl.clientHeight,
      fromUser: Date.now() <= userScrollUntil,
      menuOpen: toValue(keepVisible),
      keyboardFocus,
    }))
  }

  const onFocusIn = (event: FocusEvent) => {
    const target = event.target
    keyboardFocus = target instanceof HTMLElement && target.matches(':focus-visible')
    if (keyboardFocus) reveal()
  }

  const onFocusOut = () => {
    keyboardFocus = false
  }

  onMounted(() => {
    document.addEventListener('scroll', onScroll, true)
    document.addEventListener('wheel', markUserScroll, {passive: true, capture: true})
    document.addEventListener('touchmove', markUserScroll, {passive: true, capture: true})
    document.addEventListener('focusin', onFocusIn)
    document.addEventListener('focusout', onFocusOut)
  })

  onBeforeUnmount(() => {
    document.removeEventListener('scroll', onScroll, true)
    document.removeEventListener('wheel', markUserScroll, true)
    document.removeEventListener('touchmove', markUserScroll, true)
    document.removeEventListener('focusin', onFocusIn)
    document.removeEventListener('focusout', onFocusOut)
  })

  watch(() => route.fullPath, () => {
    userScrollUntil = 0
    reveal()
    scrollEl = null
  })
  watch(() => toValue(keepVisible), (keep) => {
    if (keep) reveal()
  })
  watch(mobile, (isMobile) => {
    if (!isMobile) reveal()
  })

  return {hidden, reveal}
}
