<template>
  <div ref="barEl" class="items-selection d-flex align-center flex-nowrap" style="height: 40px;">
    <!-- Only the count on the chip; the full wording (with size) is in the tooltip.
         First in the row: a narrow header clips the end, and the count stays visible.
         Shown with 0 too, so that the first pick does not move the buttons. -->
    <v-chip
      class="items-selection__count"
      size="small"
      variant="tonal"
      color="primary"
      label
      prepend-icon="mdi-checkbox-multiple-marked-outline"
    >
      {{ selectedCount }}
      <v-tooltip activator="parent" location="bottom">{{ selectedText }}</v-tooltip>
    </v-chip>

    <AppBarButton
      :icon="xs ? 'close' : 'select-off'"
      :text="t('appbar.buttons.unselect')"
      :action="toggleSelect"
      :icon-only="iconOnly"
    />

    <!-- Secondary commands leave the bar when the header is narrow; full labels stay in More. -->
    <AppBarButton
      v-if="!hideSecondary"
      icon="select-group"
      :text="t('appbar.buttons.selectVisible')"
      :action="selectVisible"
      :icon-only="iconOnly"
    />

    <AppBarButton
      v-if="!hideSecondary"
      icon="select-all"
      :text="t('appbar.buttons.selectAll')"
      :action="selectAll"
      :icon-only="iconOnly"
    />

    <AppBarButton
      v-if="supportsBulkEdit || itemsStore.type === 'mark'"
      icon="pencil-plus"
      :text="t('context_menu.bulk_edit')"
      :action="openBulkEdit"
      :disabled="itemsStore.selection.length === 0"
      hotkey="e"
      :icon-only="iconOnly"
      :hide-hotkey="!showHotkeys"
    />

    <AppBarButton
      v-if="!hideSecondary"
      icon="delete"
      :text="t('common.delete')"
      :action="openDelete"
      :disabled="itemsStore.selection.length === 0"
      color="error"
      hotkey="delete"
      :icon-only="iconOnly"
      :hide-hotkey="!showHotkeys"
    />

    <!-- Same body-teleported context menu as cards — nested flyouts, dividers, frosted panel. -->
    <v-btn
      icon
      variant="text"
      class="ml-1"
      :aria-label="t('appbar.buttons.more')"
      @click="openMoreMenu"
    >
      <v-icon>mdi-dots-vertical</v-icon>
    </v-btn>
  </div>
</template>

<script setup lang="ts">
import {computed, nextTick, onBeforeUnmount, onMounted, ref} from 'vue'
import {useFsBrowseSelection} from '@/stores/fsBrowseSelection'
import {useRoute} from 'vue-router'
import {selectAllMixedGridEntries} from '@/composable/mixedGridSelection'
import {useSelectionFilesize} from '@/composable/useSelectionFilesize'
import {useDisplay} from 'vuetify'
import {useI18n} from 'vue-i18n'
import {useItemsStore} from '@/stores/items'
import {useAppStore} from '@/stores/app'
import {useDialogsStore} from '@/stores/dialogs'
import {useContextMenu} from '@/stores/contextMenu'
import useItemContextMenu from '@/composable/ItemContextMenu'
import AppBarButton from '@/components/app/appbar/AppBarButton.vue'
import {getReadableFileSize} from '@/services/formatUtils'
import {typedApi} from '@/services/typedApi'
import {runBulkDeleteJob} from '@/services/bulkDeleteJob'
import {useEventBus} from '@/utils/eventBus'
import type {ContextMenuEntry, MediaItem, Tag} from '@/types/stores'
import {
  resolveSelectionBarMode,
  selectionBarIconOnly,
  selectionBarShowsHotkeys,
  type SelectionBarMode,
} from '@/utils/selectionBarLayout'
import {
  selectionBarHidesSecondary,
  selectionOverflowDelete,
  selectionOverflowLead,
} from '@/utils/selectionBarMenu'

const fsSelection = useFsBrowseSelection()
const route = useRoute()
const itemsStore = useItemsStore()
const appStore = useAppStore()
const dialogsStore = useDialogsStore()
const contextMenuStore = useContextMenu()
const eventBus = useEventBus()
const {t} = useI18n()
const {xs} = useDisplay()
const barEl = ref<HTMLElement | null>(null)
const barMode = ref<SelectionBarMode>('full')
let barObserver: ResizeObserver | null = null

const showHotkeys = computed(() => selectionBarShowsHotkeys(barMode.value))
const iconOnly = computed(() => selectionBarIconOnly(barMode.value))
const hideSecondary = computed(() => selectionBarHidesSecondary(barMode.value, xs.value))

let measurement = 0
async function measureBar() {
  const bar = barEl.value
  if (!bar) return
  const version = ++measurement
  bar.dataset.measuring = ''
  const modes: SelectionBarMode[] = ['full', 'no-hotkeys', 'icons', 'minimal']
  // Translated labels can exceed the estimate even on a wide desktop.
  for (const mode of modes.slice(modes.indexOf(resolveSelectionBarMode(bar.clientWidth)))) {
    barMode.value = mode
    await nextTick()
    if (measurement !== version || bar.scrollWidth <= bar.clientWidth) break
  }
  if (measurement === version) delete bar.dataset.measuring
}

onMounted(() => {
  measureBar()
  const host = barEl.value
  if (!host || typeof ResizeObserver === 'undefined') return
  barObserver = new ResizeObserver(() => measureBar())
  // Fitting the commands gives spare room back to the tabs. Observing the fitted
  // row itself would feed that smaller width back into the next measurement.
  const header = host.closest('.content-actions-preview')
  barObserver.observe(header ?? host)
  const search = header?.querySelector('.app-header__search')
  if (search) barObserver.observe(search)
})

onBeforeUnmount(() => {
  barObserver?.disconnect()
  barObserver = null
})

const supportsBulkEdit = computed(() =>
  itemsStore.type === 'media' || itemsStore.type === 'tag',
)

const selectionMeta = computed(() => {
  const metaId = itemsStore.environment.meta_id
  if (!metaId) return null
  return appStore.meta.find((item) => item.id === metaId) ?? null
})

function resolveRepresentativeItem(): MediaItem | Tag {
  const id = itemsStore.selection[0]
  if (id != null) {
    const fromPage = itemsStore.entities.find((entry) => Number(entry.id) === Number(id))
    if (fromPage) return fromPage
  }
  return (itemsStore.entities[0] ?? {id: 0, name: ''}) as MediaItem | Tag
}

const {filesize, loading: sizeLoading} = useSelectionFilesize()
const filesizes = computed(() => filesize.value == null
  ? (sizeLoading.value ? '…' : '—')
  : getReadableFileSize(filesize.value))

const selectedCount = computed(() => (
  itemsStore.selection.length + (route.path === '/folders' ? fsSelection.selectedCount : 0)
))

/** Total size of the selection; only media know it (not folder entries picked on /folders). */
const selectedSize = computed(() => (
  itemsStore.type === 'media' && !(route.path === '/folders' && fsSelection.selectedCount)
    ? filesizes.value
    : ''
))

/** Full wording for the count chip's tooltip. */
const selectedText = computed(() => {
  let text = `${selectedCount.value} ${t('appbar.buttons.selected')}`
  if (selectedSize.value) text += `, ${selectedSize.value}`
  return text
})

function toggleSelect() {
  itemsStore.toggleSelectMode()
}

function overflowLead(): ContextMenuEntry[] {
  return selectionOverflowLead({
    hideSecondary: hideSecondary.value,
    selectVisible: t('appbar.buttons.selectVisible'),
    selectAll: t('appbar.buttons.selectAll'),
    onSelectVisible: selectVisible,
    onSelectAll: () => { void selectAll() },
  })
}

function menuHasDelete(entries: ContextMenuEntry[]): boolean {
  return entries.some((entry) => entry.type === 'item' && entry.name === t('common.delete'))
}

function openMoreMenu(event: MouseEvent) {
  const rect = (event.currentTarget as HTMLElement | null)?.getBoundingClientRect()
  const x = rect ? rect.left : event.clientX
  const y = rect ? rect.bottom + 4 : event.clientY

  // Markers and playlists do not use the media context menu.
  if (!supportsBulkEdit.value) {
    contextMenuStore.showContextMenu({
      content: [...overflowLead(), {
        type: 'item',
        name: t('common.delete'),
        icon: 'delete',
        color: 'red',
        disabled: itemsStore.selection.length === 0,
        action: openDelete,
      }],
      selectionCount: selectedCount.value,
      x,
      y,
    })
    return
  }

  // Same builder and payload as Item.vue — identical panel, flyouts and stage preview.
  const item = resolveRepresentativeItem()
  const {getContextMenu} = useItemContextMenu(
    item,
    itemsStore.type,
    selectionMeta.value,
    true,
    null,
  )

  const cardMenu = getContextMenu() as ContextMenuEntry[]
  contextMenuStore.showContextMenu({
    content: [
      ...overflowLead(),
      ...cardMenu,
      ...selectionOverflowDelete({
        hideDelete: hideSecondary.value,
        alreadyListed: menuHasDelete(cardMenu),
        name: t('common.delete'),
        disabled: itemsStore.selection.length === 0,
        action: openDelete,
      }),
    ],
    selectionCount: selectedCount.value,
    x,
    y,
    tagMeta: selectionMeta.value,
    targetItemId: Number(item.id) || null,
    detailMedia: itemsStore.type === 'media' ? item as MediaItem : null,
  })
}

function openBulkEdit() {
  if (itemsStore.type === 'mark') {
    dialogsStore.bulkMarkIds = [...itemsStore.selection]
    return
  }
  if (!supportsBulkEdit.value || itemsStore.selection.length === 0) return
  dialogsStore.bulkEditingItems = true
  itemsStore.isSelect = false
}

function openDelete() {
  if (itemsStore.selection.length === 0) return

  if (itemsStore.type === 'mark') {
    openMarkDelete()
    return
  }
  if (itemsStore.type === 'playlist') {
    openPlaylistDelete()
    return
  }

  const {deleteItem} = useItemContextMenu(
    resolveRepresentativeItem(),
    itemsStore.type,
    selectionMeta.value,
    true,
    null,
  )
  deleteItem()
}

async function deleteSelection(
  selected: number[],
  type: 'Mark' | 'Playlist' | 'SavedFilter',
  reloadEvent: 'markers:reload' | 'playlists:reload',
) {
  if (!selected.length) return
  const sign = type === 'SavedFilter' ? -1 : 1
  const ids = selected.map(id => id * sign)
  const permanent = Boolean(dialogsStore.confirm.checkBox)
  const own = new Set(selected)
  await runBulkDeleteJob({
    ids,
    permanent,
    start: () => typedApi.startEntityDeleteJob(type, {ids, permanent}),
    onSettled: ({failedIds, remainingIds}) => {
      // Only what was not deleted stays selected.
      const left = [...failedIds, ...remainingIds].map(id => id * sign)
      itemsStore.selection = [...itemsStore.selection.filter(id => !own.has(id)), ...left]
      if (!itemsStore.selection.length) itemsStore.clearSelection()
      else itemsStore.isSelect = true
      eventBus.emit(reloadEvent)
    },
  })
}

function openMarkDelete() {
  const ids = [...itemsStore.selection]
  const count = ids.length
  dialogsStore.confirm.checkBox = false
  dialogsStore.confirm.checkBox2 = false
  dialogsStore.confirm.checkBox2RequiresPrimary = false
  dialogsStore.confirm.checkBoxText = t('actions.delete_permanently')
  dialogsStore.confirm.checkBox2Text = ''
  dialogsStore.confirm.confirmText = t('common.delete_count', {count})
  dialogsStore.confirm.text = t('markers.delete_selected_confirm', {count})
  dialogsStore.confirm.permanentText = t('media.delete_permanently_confirm')
  dialogsStore.confirm.action = () => deleteSelection(ids, 'Mark', 'markers:reload')
  dialogsStore.confirm.show = true
}

function openPlaylistDelete() {
  const ids = [...itemsStore.selection]
  const count = ids.length
  dialogsStore.confirm.checkBox = false
  dialogsStore.confirm.checkBox2 = false
  dialogsStore.confirm.checkBox2RequiresPrimary = false
  dialogsStore.confirm.checkBoxText = t('actions.delete_permanently')
  dialogsStore.confirm.checkBox2Text = ''
  dialogsStore.confirm.confirmText = t('common.delete_count', {count})
  dialogsStore.confirm.text = t('playlists.delete_selected_confirm', {count})
  dialogsStore.confirm.permanentText = t('playlists.delete_permanently_confirm')
  dialogsStore.confirm.action = async () => {
    // Smart playlists are saved filters and carry negative ids in the selection.
    await deleteSelection(ids.filter(id => id > 0), 'Playlist', 'playlists:reload')
    await deleteSelection(ids.filter(id => id < 0), 'SavedFilter', 'playlists:reload')
  }
  dialogsStore.confirm.show = true
}

function selectVisible() {
  if (route.path === '/folders') selectAllMixedGridEntries()
  else itemsStore.selectAllOnPage()
}

async function selectAll() {
  if (route.path === '/folders') selectAllMixedGridEntries()
  else await itemsStore.selectAllFiltered()
}
</script>

<style scoped>
.items-selection {
  min-width: 0;
  width: 100%;
}

.items-selection__count {
  flex-shrink: 0;
  margin-inline-end: 4px;
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
  /* Opaque base so the blurred cards under the app bar don't show through the tonal tint. */
  background-color: rgb(var(--v-theme-surface));
}

.items-selection__count :deep(.v-chip__underlay) {
  opacity: 0.22;
}
</style>
