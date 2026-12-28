import {computed, onScopeDispose, shallowRef, watch} from 'vue'

const shown = shallowRef(0)

/** A panel or a menu opened from the app bar is on the screen: toasts shrink to icons for it. */
export const appBarPanelShown = computed(() => shown.value > 0)

/** Counts a panel or a menu as shown while `source` is true; released with the component. */
export function trackAppBarPanel(source: () => boolean): void {
  let counted = false
  const set = (next: boolean) => {
    if (next === counted) return
    counted = next
    shown.value += next ? 1 : -1
  }
  watch(source, set, {immediate: true, flush: 'sync'})
  onScopeDispose(() => set(false))
}
