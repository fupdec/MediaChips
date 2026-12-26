import {nextTick, onBeforeUnmount, onMounted, ref, watch, type Ref} from 'vue'
import {useRoute} from 'vue-router'
import {useDisplay} from 'vuetify'
import {getMainScrollEl} from '@/utils/mainScroll'
import {isPlayerUiActive} from '@/utils/playerShellState'
import {
  emptyBottomBarScrollState,
  nextBottomBarScrollState,
  type BottomBarScrollState,
} from '@/utils/bottomBarScroll'

export function useBottomBarAutoHide(menuOpen: Ref<boolean>) {
  const route = useRoute()
  const {mobile} = useDisplay()
  const hidden = ref(false)
  let state: BottomBarScrollState = emptyBottomBarScrollState()
  let scrollEl: HTMLElement | null = null
  let userScrollUntil = 0
  let keyboardFocus = false

  const apply = (next: BottomBarScrollState) => {
    state = next
    hidden.value = mobile.value ? next.hidden : false
  }

  const reveal = () => {
    apply({...state, hidden: false, downTravel: 0, upTravel: 0})
  }

  const markUserScroll = () => {
    userScrollUntil = Date.now() + 180
  }

  const onScroll = () => {
    if (!scrollEl || isPlayerUiActive.value) return
    apply(nextBottomBarScrollState(state, {
      scrollTop: scrollEl.scrollTop,
      scrollHeight: scrollEl.scrollHeight,
      clientHeight: scrollEl.clientHeight,
      fromUser: Date.now() <= userScrollUntil,
      menuOpen: menuOpen.value,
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

  const bind = () => {
    const next = getMainScrollEl() as HTMLElement | null
    if (next === scrollEl) return
    scrollEl?.removeEventListener('scroll', onScroll)
    scrollEl?.removeEventListener('wheel', markUserScroll)
    scrollEl?.removeEventListener('touchmove', markUserScroll)
    scrollEl = next
    if (!scrollEl) return
    state = emptyBottomBarScrollState(scrollEl.scrollTop)
    scrollEl.addEventListener('scroll', onScroll, {passive: true})
    scrollEl.addEventListener('wheel', markUserScroll, {passive: true})
    scrollEl.addEventListener('touchmove', markUserScroll, {passive: true})
  }

  onMounted(() => {
    bind()
    void nextTick(bind)
    document.addEventListener('focusin', onFocusIn)
    document.addEventListener('focusout', onFocusOut)
  })

  onBeforeUnmount(() => {
    scrollEl?.removeEventListener('scroll', onScroll)
    scrollEl?.removeEventListener('wheel', markUserScroll)
    scrollEl?.removeEventListener('touchmove', markUserScroll)
    document.removeEventListener('focusin', onFocusIn)
    document.removeEventListener('focusout', onFocusOut)
  })

  watch(() => route.fullPath, () => {
    reveal()
    void nextTick(bind)
  })
  watch(menuOpen, (open) => {
    if (open) reveal()
  })
  watch(mobile, (isMobile) => {
    if (!isMobile) reveal()
  })

  return {hidden, reveal}
}
