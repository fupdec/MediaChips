import {computed, onScopeDispose, ref, toValue, watch, type MaybeRefOrGetter} from 'vue'

/**
 * Stays true for `durationMs` after `active` turns false, so an element can play its
 * leave transition before it is unmounted. Turning active again keeps the same element,
 * which lets CSS transitions reverse from wherever they are.
 */
export function useLingering(active: MaybeRefOrGetter<boolean>, durationMs: number) {
  const lingering = ref(false)
  let timer: ReturnType<typeof setTimeout> | undefined

  // Sync: there must be no moment when both flags are false, or the element unmounts.
  watch(() => toValue(active), (isActive) => {
    clearTimeout(timer)
    lingering.value = !isActive
    if (!isActive) {
      timer = setTimeout(() => {
        lingering.value = false
      }, durationMs)
    }
  }, {flush: 'sync'})

  onScopeDispose(() => clearTimeout(timer))

  return computed(() => toValue(active) || lingering.value)
}
