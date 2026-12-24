import {watch} from 'vue'
import {useRouter} from 'vue-router'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {useFsBrowseSelection} from '@/stores/fsBrowseSelection'
import {itemsSelectionScopeKey, selectionAnchorKey} from '@/utils/itemsSelectionScope'
import {routeScopeKey} from '@/utils/leaveCheck'
import {clearMixedGridAnchor} from '@/composable/useBrowserLayoutHotkeys'
import {isSelectionDebugEnabled, logSelectionChange} from '@/composable/selectionDebug'

/** Mounted once in the app shell, so leaving a list also invalidates its selection. */
export function useItemsSelectionScope() {
  const router = useRouter()
  const app = useAppStore()
  const items = useItemsStore()
  const fs = useFsBrowseSelection()
  watch(() => JSON.stringify([
    app.dbPath, routeScopeKey(router.currentRoute.value), itemsSelectionScopeKey(items),
  ]), () => {
    items.clearSelection()
    fs.clearSelection()
    clearMixedGridAnchor()
  }, {flush: 'sync'})

  if (isSelectionDebugEnabled()) {
    console.info('[selection] debug logging enabled')
    // Sync flush so the stack still points at the code that assigned the selection.
    watch(() => items.selection, (after, before) => {
      logSelectionChange({before: before ?? [], after}, {
        route: router.currentRoute.value.fullPath,
        page: items.page,
        loaded: items.itemsOnPage.length,
        isSelect: items.isSelect,
      })
    }, {flush: 'sync'})
  }

  watch(() => items.isSelect, enabled => {
    if (!enabled) clearMixedGridAnchor()
  }, {flush: 'sync'})

  watch(() => selectionAnchorKey(items), () => {
    // An anchor belongs to one page/order; the selected IDs belong to the whole query.
    items.resetSelectionAnchor()
    clearMixedGridAnchor()
  }, {flush: 'sync'})
}
