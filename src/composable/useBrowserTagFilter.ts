import {nextTick} from 'vue'
import {useRouter, useRoute} from 'vue-router'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {useItemsPageCommands, isItemsPageCommandsRegistered} from '@/composable/itemsPageCommands'
import {getFilterObject} from '@/services/formatUtils'
import {mediaTypePath} from '@/composable/useLibraryNavItems'
import type {Tag} from '@/types/stores'

export const BROWSER_SIDEBAR_TAG_NOTE = 'browser-sidebar-tag'

async function waitForMediaListReady(timeoutMs = 2500): Promise<boolean> {
  const started = Date.now()
  while (Date.now() - started < timeoutMs) {
    if (isItemsPageCommandsRegistered()) return true
    await new Promise((resolve) => setTimeout(resolve, 40))
  }
  return isItemsPageCommandsRegistered()
}

export function useBrowserTagFilter() {
  const router = useRouter()
  const route = useRoute()
  const appStore = useAppStore()
  const itemsStore = useItemsStore()
  const pageCommands = useItemsPageCommands()

  function isTagFilterActive(tagId: number): boolean {
    return itemsStore.filters.some((filter) => {
      if (!filter.active) return false
      if (filter.type !== 'array') return false
      const values = Array.isArray(filter.val) ? filter.val : []
      return values.map(Number).includes(Number(tagId))
    })
  }

  async function ensureMediaPage(): Promise<boolean> {
    if (route.path === '/media' && route.query.mediaTypeId) {
      return waitForMediaListReady(800)
    }

    const mediaTypeId =
      itemsStore.environment.media_type_id
      ?? appStore.mediaTypes.find((item) => !item.hidden)?.id

    if (mediaTypeId == null) return false

    await router.push(mediaTypePath(mediaTypeId))
    await nextTick()
    // Page init reloads filters from the server; wait until the list commands exist
    // so the sidebar filter is applied after that reset, not before it.
    return waitForMediaListReady()
  }

  async function filterByTag(tag: Pick<Tag, 'id' | 'metaId'>): Promise<void> {
    const metaId = Number(tag.metaId)
    const tagId = Number(tag.id)
    if (!Number.isFinite(metaId) || !Number.isFinite(tagId)) return

    const ready = await ensureMediaPage()
    if (!ready) return

    const remaining = itemsStore.filters.filter(
      (filter) => filter.note !== BROWSER_SIDEBAR_TAG_NOTE,
    )

    remaining.push(getFilterObject({
      param: metaId,
      type: 'array',
      cond: 'in all',
      val: [tagId],
      note: BROWSER_SIDEBAR_TAG_NOTE,
      lock: false,
      metaId,
      active: true,
    }))

    // Same path as tag-page quick filters: write the store, then reload the grid.
    // Do not go through Filters.apply()/setFilters — that can bail on validation or
    // reload saved filters from the server and drop this row before the list updates.
    itemsStore.filters = remaining
    itemsStore.updateState({key: 'page', value: 1})
    await nextTick()
    await Promise.resolve(pageCommands.reloadItems())
  }

  async function clearBrowserTagFilters(): Promise<void> {
    const before = itemsStore.filters.length
    itemsStore.filters = itemsStore.filters.filter(
      (filter) => filter.note !== BROWSER_SIDEBAR_TAG_NOTE,
    )
    if (itemsStore.filters.length === before) return

    itemsStore.updateState({key: 'page', value: 1})
    await nextTick()
    await Promise.resolve(pageCommands.reloadItems())
  }

  return {
    isTagFilterActive,
    filterByTag,
    clearBrowserTagFilters,
  }
}
