import {onBeforeUnmount, onMounted, ref, watch} from 'vue'
import {useRouter} from 'vue-router'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {usePlayerStore} from '@/stores/player'
import {useContextMenu} from '@/stores/contextMenu'
import {useReviewModeStore} from '@/stores/reviewMode'
import {useImageViewerStore} from '@/stores/imageViewer'
import {useDialogsStore} from '@/stores/dialogs'
import {isItemsGridRoute} from '@/composable/useBrowserLayout'
import {isTypingTarget} from '@/utils/keyboardTarget'
import {resolveRatingHotkey} from '@/utils/ratingHotkeys'
import {keyboardRatingText, useKeyboardRating} from '@/composable/useKeyboardRating'
import {i18n} from '@/i18n/loadLocale'

const HINT_MS = 1800

function hasBlockingOverlay(): boolean {
  // Passive tooltips appear on hover and should not prevent rating the selected cards.
  return Boolean(document.querySelector('.v-overlay--active:not(.v-tooltip)'))
}

export function useLibraryKeyboardRating() {
  const router = useRouter()
  const app = useAppStore()
  const items = useItemsStore()
  const player = usePlayerStore()
  const contextMenu = useContextMenu()
  const review = useReviewModeStore()
  const imageViewer = useImageViewerStore()
  const dialogs = useDialogsStore()
  const {save} = useKeyboardRating()

  const hint = ref('')
  let timer: ReturnType<typeof setTimeout> | undefined
  let request = 0
  let disposed = false

  function clearHint() {
    clearTimeout(timer)
    timer = undefined
    hint.value = ''
  }

  function invalidateHint() {
    request++
    clearHint()
  }

  async function rate(ids: number[], rating: number) {
    const version = ++request
    const saved = await save(ids, rating)
    if (disposed || version !== request) return
    clearHint()
    if (!saved || player.active) return
    let text = keyboardRatingText(rating)
    if (ids.length > 1) {
      text += ` · ${i18n.global.t('keyboard_shortcuts.rating_selected_count', {count: ids.length})}`
    }
    hint.value = text
    timer = setTimeout(clearHint, HINT_MS)
  }

  function onKeyDown(event: KeyboardEvent) {
    const rating = resolveRatingHotkey(event)
    if (rating === null || event.defaultPrevented) return
    if (!isItemsGridRoute(router.currentRoute.value.path)) return
    if (items.type !== 'media' || !items.selection.length) return
    if (app.isLocked || player.active || review.active || imageViewer.active) return
    if (contextMenu.show || hasBlockingOverlay() || isTypingTarget(event.target)) return
    if (
      dialogs.mediaEditing.show || dialogs.bulkEditingItems || dialogs.confirm.show
      || dialogs.textPreview.show || dialogs.comicReader.show
    ) return

    const ids = [...new Set(items.selection.map(Number).filter((id) => Number.isInteger(id) && id > 0))]
    if (!ids.length) return

    event.preventDefault()
    event.stopPropagation()
    if (event.repeat) return
    void rate(ids, rating)
  }

  watch(
    () => [items.selection, router.currentRoute.value.fullPath, app.dbPath, player.active] as const,
    invalidateHint,
    {flush: 'sync'},
  )

  onMounted(() => {
    window.addEventListener('keydown', onKeyDown)
  })

  onBeforeUnmount(() => {
    disposed = true
    clearHint()
    window.removeEventListener('keydown', onKeyDown)
  })

  return {hint}
}
