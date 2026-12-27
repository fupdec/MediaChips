import {nextTick, onBeforeUnmount, watch, type Ref} from 'vue'
import {useRoute} from 'vue-router'
import {useI18n} from 'vue-i18n'
import {typedApi} from '@/services/typedApi'
import {useItemsStore} from '@/stores/items'
import {getMainScrollEl} from '@/utils/mainScroll'
import {getLayoutTopInScroll} from '@/utils/gridLayout'
import {useDialogsStore} from '@/stores/dialogs'
import {useItemsFiltersController} from '@/composable/itemsFiltersController'
import {setNotification} from '@/services/notificationService'
import {
  cancelLibraryReveal,
  indexOfMediaId,
  isLibraryRevealCurrent,
  libraryRevealRequest,
  libraryRevealReturn,
  mediaRowIsGone,
  pageForMediaIndex,
  snapshotLibraryView,
} from '@/utils/libraryReveal'
import type {ItemsPageProps, ItemsPageListQuery} from '@/types/itemsPage'

const WAIT_MS = 40
const WAIT_TRIES = 50

export function useLibraryReveal(options: {
  props: ItemsPageProps
  pageInitialized: Ref<boolean>
  isInfinite: Ref<boolean>
  jumpInfiniteWindow: (seekIndex: number) => Promise<boolean>
  changePage: (page: number) => void
  listQuery: () => ItemsPageListQuery | null
}) {
  const route = useRoute()
  const {t} = useI18n()
  const itemsStore = useItemsStore()
  const dialogsStore = useDialogsStore()
  const filtersController = useItemsFiltersController()
  let running = 0

  const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms))

  const findCard = (id: number) => (
    document.querySelector(`.items-page-grid .item[data-item-id="${id}"]`) as HTMLElement | null
  )

  const waitForCard = async (id: number, token: number) => {
    for (let i = 0; i < WAIT_TRIES; i += 1) {
      if (!isLibraryRevealCurrent(token)) return null
      const card = findCard(id)
      if (card) return card
      await nextTick()
      await wait(WAIT_MS)
    }
    return findCard(id)
  }

  const highlight = (card: HTMLElement) => {
    card.dataset.libraryReveal = 'true'
    if (!card.hasAttribute('tabindex')) card.setAttribute('tabindex', '-1')
    card.focus({preventScroll: true})
    window.setTimeout(() => { delete card.dataset.libraryReveal }, 1800)
  }

  const position = async (id: number) => {
    if (itemsStore.listScopeIds?.length) return indexOfMediaId(itemsStore.listScopeIds, id)
    const query = options.listQuery()
    if (!query) return -1
    const response = await typedApi.getMediaPosition(id, {...query})
    return response.data.index
  }

  const seekGrid = (index: number) => {
    const grid = document.querySelector<HTMLElement>('.items-virtual-grid')
    const scroll = getMainScrollEl()
    if (!grid || !scroll) return
    const columns = Number(grid.dataset.columnCount)
    const height = Number(grid.dataset.rowHeight)
    if (!columns || !height) return
    const row = Math.floor(index / columns)
    scroll.scrollTop = getLayoutTopInScroll(grid, scroll) + (row + 0.5) * height - scroll.clientHeight / 2
  }

  const openUnfiltered = async (token: number) => {
    if (!isLibraryRevealCurrent(token)) return
    libraryRevealReturn.value = snapshotLibraryView(itemsStore)
    itemsStore.quick = snapshotLibraryView({}).quick
    itemsStore.listScopeIds = null
    itemsStore.listScope = null
    itemsStore.find_duplicates = false
    itemsStore.page = 1
    await filtersController.deactivateAll()
    await nextTick()
    if (!isLibraryRevealCurrent(token)) return
    await reveal(token)
  }

  const reveal = async (token: number) => {
    const pending = libraryRevealRequest.value
    if (!pending || pending.token !== token) return
    if (options.props.items_type !== 'media') return
    if (Number(options.props.mediaTypeId) !== pending.mediaTypeId) return
    if (!options.pageInitialized.value) return

    const run = ++running
    try {
      const row = await typedApi.getMediaById(pending.mediaId)
      if (run !== running || !isLibraryRevealCurrent(token)) return
      if (mediaRowIsGone(row.data as {id?: unknown; deletedAt?: unknown} | null)) {
        setNotification({type: 'warning', text: t('globalSearch.show_in_library_missing')})
        cancelLibraryReveal(token)
        return
      }

      let card = findCard(pending.mediaId)
      if (!card) {
        const index = await position(pending.mediaId)
        if (run !== running || !isLibraryRevealCurrent(token)) return
        if (index < 0) {
          dialogsStore.confirm.variant = 'confirm'
          dialogsStore.confirm.checkBox = false
          dialogsStore.confirm.checkBox2 = false
          dialogsStore.confirm.confirmText = t('globalSearch.show_in_library_open_unfiltered')
          dialogsStore.confirm.text = t('globalSearch.show_in_library_filtered')
          dialogsStore.confirm.action = () => { void openUnfiltered(token) }
          dialogsStore.confirm.show = true
          return
        }
        if (options.isInfinite.value) {
          seekGrid(index)
          for (let attempt = 0; attempt < 8; attempt += 1) {
            if (!isLibraryRevealCurrent(token)) return
            const jumped = await options.jumpInfiniteWindow(index)
            if (jumped && isLibraryRevealCurrent(token)) seekGrid(index)
            if (jumped || findCard(pending.mediaId)) break
            await wait(WAIT_MS)
          }
        } else {
          const page = pageForMediaIndex(index, itemsStore.limit)
          if (page !== itemsStore.page) options.changePage(page)
        }
        card = await waitForCard(pending.mediaId, token)
      } else {
        card = await waitForCard(pending.mediaId, token)
      }

      if (run !== running || !isLibraryRevealCurrent(token)) return
      if (!card) {
        setNotification({type: 'warning', text: t('globalSearch.show_in_library_failed')})
        cancelLibraryReveal(token)
        return
      }
      card.scrollIntoView({block: 'center', behavior: 'instant'})
      // A virtual row or retained shell can be replaced on the first scroll frame.
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))
      if (run !== running || !isLibraryRevealCurrent(token)) return
      const target = await waitForCard(pending.mediaId, token)
      if (target && run === running && isLibraryRevealCurrent(token)) highlight(target)
      cancelLibraryReveal(token)
    } catch {
      if (run === running && isLibraryRevealCurrent(token)) {
        setNotification({type: 'warning', text: t('globalSearch.show_in_library_failed')})
        cancelLibraryReveal(token)
      }
    }
  }

  const restorePrevious = async () => {
    const snap = libraryRevealReturn.value
    if (!snap) return
    libraryRevealReturn.value = null
    itemsStore.quick = snap.quick
    itemsStore.filtersJoin = snap.filtersJoin
    itemsStore.listScopeIds = snap.listScopeIds
    itemsStore.listScope = snap.listScope as typeof itemsStore.listScope
    itemsStore.find_duplicates = snap.findDuplicates
    await filtersController.applySaved(snap.filters.filter(row => !row.lock && !row.removed))
  }

  watch(
    [libraryRevealRequest, options.pageInitialized, () => options.props.mediaTypeId],
    () => {
      const pending = libraryRevealRequest.value
      if (!pending) return
      void reveal(pending.token)
    },
  )

  watch(() => route.fullPath, () => {
    libraryRevealReturn.value = null
    const pending = libraryRevealRequest.value
    if (!pending) return
    if (route.path !== '/media' || Number(route.query.mediaTypeId) !== pending.mediaTypeId) {
      cancelLibraryReveal(pending.token)
    }
  })

  onBeforeUnmount(() => {
    running += 1
    libraryRevealReturn.value = null
  })

  return {restorePrevious}
}
