import {computed, onScopeDispose, ref, watch} from 'vue'
import {useFoldersBrowserFocus} from '@/composable/useFoldersBrowserFocus'
import {setOption} from '@/services/settingsService'
import {useItemsStore} from '@/stores/items'
import {useSettingsStore} from '@/stores/settings'

/**
 * An empty inspector only takes room from the grid, so it stays away until something is selected. After that it
 * is there for the rest of the session: a panel that came and went with the selection would move the cards on
 * every click. The `inspectorCollapsed` setting is the user's own choice to hide it and always wins.
 */
const needed = ref(false)

/** Longer than a double click: cards that moved after the first click would take the second one. */
export const INSPECTOR_OPEN_DELAY_MS = 400
/** The panel slides in and the cards take their new width. */
const REFLOW_MS = 400

export function useInspectorVisibility() {
  const settingsStore = useSettingsStore()
  const inspectorOpen = computed(() => settingsStore.inspectorCollapsed !== '1' && needed.value)

  function toggleInspector(): void {
    if (inspectorOpen.value) {
      void setOption('1', 'inspectorCollapsed')
      return
    }
    needed.value = true
    if (settingsStore.inspectorCollapsed === '1') void setOption('0', 'inspectorCollapsed')
  }

  return {inspectorOpen, toggleInspector}
}

/** Opens the inspector on the first selection. For the inspector itself: it is mounted on every page that has one. */
export function useInspectorAutoOpen(): void {
  const itemsStore = useItemsStore()
  const {focused} = useFoldersBrowserFocus()
  const {inspectorOpen} = useInspectorVisibility()
  let openTimer: ReturnType<typeof setTimeout> | undefined
  let scrollTimer: ReturnType<typeof setTimeout> | undefined

  const selectedId = () => itemsStore.selection[0] ?? itemsStore.selected_last ?? null
  const hasContent = () => selectedId() != null || focused.value?.kind === 'pending'

  function open(): void {
    if (!hasContent()) return
    needed.value = true
    if (!inspectorOpen.value) return
    // The narrower grid has other rows: bring back the card that was picked.
    scrollTimer = setTimeout(() => {
      const id = selectedId()
      if (id == null) return
      document.querySelector(`.item[data-item-id="${id}"]`)?.scrollIntoView({block: 'nearest', inline: 'nearest'})
    }, REFLOW_MS)
  }

  watch(
    () => [itemsStore.selected_last, itemsStore.selection.length, focused.value],
    () => {
      // Each further click starts the wait again, so a quick series of picks is not disturbed either.
      clearTimeout(openTimer)
      if (needed.value || !hasContent()) return
      openTimer = setTimeout(open, INSPECTOR_OPEN_DELAY_MS)
    },
    {immediate: true},
  )

  onScopeDispose(() => {
    clearTimeout(openTimer)
    clearTimeout(scrollTimer)
  })
}
