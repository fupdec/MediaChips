import {computed, onScopeDispose, shallowRef, watchEffect, type ComputedRef} from 'vue'
import type {AppBarOverflowAction} from '@/components/app/appbar/overflowActions'

/**
 * Page-specific actions for the content header. A page registers them while it is mounted; the
 * header shows them next to its own page actions (as buttons while they fit, else in "more").
 */
const registered = shallowRef<{owner: symbol; actions: AppBarOverflowAction[]}[]>([])

export const pageHeaderActions: ComputedRef<AppBarOverflowAction[]> = computed(() =>
  registered.value.flatMap(entry => entry.actions),
)

function setActions(owner: symbol, actions: AppBarOverflowAction[] | null): void {
  const rest = registered.value.filter(entry => entry.owner !== owner)
  registered.value = actions && actions.length > 0 ? [...rest, {owner, actions}] : rest
}

/** Call from a page's setup: keeps the header in step with `getActions` until the page unmounts. */
export function usePageHeaderActions(getActions: () => AppBarOverflowAction[]): void {
  const owner = Symbol('page-header-actions')
  const stop = watchEffect(() => setActions(owner, getActions()))
  onScopeDispose(() => {
    stop()
    setActions(owner, null)
  })
}

/** For tests. */
export function resetPageHeaderActions(): void {
  registered.value = []
}
