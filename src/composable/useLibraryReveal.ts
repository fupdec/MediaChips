import {nextTick, onBeforeUnmount, watch, type Ref} from 'vue'
import {useRoute} from 'vue-router'
import {useI18n} from 'vue-i18n'
import {typedApi} from '@/services/typedApi'
import {useItemsStore} from '@/stores/items'
import {useAppStore} from '@/stores/app'
import {useDialogsStore} from '@/stores/dialogs'
import {useItemsFiltersController} from '@/composable/itemsFiltersController'
import {resolveRequestFilters} from '@/utils/quickFilters'
import {getDuplicatesGroupKey} from '@/utils/mediaSortFilter'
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
import type {ItemsPageProps} from '@/types/itemsPage'

const WAIT_MS = 40
const WAIT_TRIES = 50

export function useLibraryReveal(options: {
  props: ItemsPageProps
  pageInitialized: Ref<boolean>
  isInfinite: Ref<boolean>
  jumpInfiniteWindow: (seekIndex: number) => Promise<boolean>
  changePage: (page: number) => void
  getItemsFromDb: () => Promise<void>
}) {
  const route = useRoute()
  const {t} = useI18n()
  const itemsStore = useItemsStore()
  const appStore = useAppStore()
  const dialogsStore = useDialogsStore()
  const filtersController = useItemsFiltersController()
  let running = 0

  const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms))

  const findCard = (id: number) => (
    document.querySelector(`.item[data-item-id="${id}"]`) as HTMLElement | null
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
    const reduce = window.matchMedia('(prefers-reduced-motion: reduce)').matches
    card.scrollIntoView({block: 'center', inline: 'nearest', behavior: reduce ? 'auto' : 'smooth'})
    card.classList.add('item--library-reveal')
    if (!card.hasAttribute('tabindex')) card.setAttribute('tabindex', '-1')
    card.focus({preventScroll: true})
    window.setTimeout(() => card.classList.remove('item--library-reveal'), reduce ? 0 : 1800)
  }

  const currentIds = async () => {
    const mediaTypeId = Number(options.props.mediaTypeId)
    const mediaType = appStore.mediaTypes?.find((item) => item.id === mediaTypeId)
    const response = await typedApi.getMediaIds({
      mediaTypeId,
      ...resolveRequestFilters(itemsStore),
      sortBy: itemsStore.sortBy,
      direction: itemsStore.sortDir,
      find_duplicates: itemsStore.find_duplicates,
      duplicates_by: getDuplicatesGroupKey(mediaType, itemsStore.duplicates_by),
    })
    const ids = [...new Set(response.data.ids || [])].map(Number)
    const scoped = itemsStore.listScopeIds ? new Set(itemsStore.listScopeIds) : null
    return scoped ? ids.filter((id) => scoped.has(id)) : ids
  }

  const openUnfiltered = async (token: number) => {
    libraryRevealReturn.value = snapshotLibraryView(itemsStore)
    itemsStore.quick = snapshotLibraryView({}).quick
    itemsStore.listScopeIds = null
    itemsStore.listScope = null
    itemsStore.find_duplicates = false
    filtersController.deactivateAll()
    await nextTick()
    await options.getItemsFromDb()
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
        const ids = await currentIds()
        if (run !== running || !isLibraryRevealCurrent(token)) return
        const index = indexOfMediaId(ids, pending.mediaId)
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
          for (let attempt = 0; attempt < 8; attempt += 1) {
            if (!isLibraryRevealCurrent(token)) return
            const jumped = await options.jumpInfiniteWindow(index)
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

      if (run !== running || !isLibraryRevealCurrent(token) || !card) return
      highlight(card)
      cancelLibraryReveal(token)
    } catch {
      if (run === running && isLibraryRevealCurrent(token)) {
        setNotification({type: 'warning', text: t('globalSearch.show_in_library_missing')})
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
    await filtersController.applySaved(snap.filters)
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
    const pending = libraryRevealRequest.value
    if (!pending) return
    if (options.props.items_type !== 'media' || Number(route.query.mediaTypeId) !== pending.mediaTypeId) {
      cancelLibraryReveal(pending.token)
    }
  })

  onBeforeUnmount(() => {
    running += 1
  })

  return {restorePrevious}
}
