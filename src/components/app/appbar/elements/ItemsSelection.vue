<template>
  <div class="d-flex align-center flex-nowrap" style="height: 40px;">
    <AppBarButton
      icon="select-off"
      :text="t('appbar.buttons.unselect')"
      :action="toggleSelect"
    />

    <AppBarButton
      icon="select-group"
      :text="t('appbar.buttons.selectVisible')"
      :action="selectVisible"
    />

    <AppBarButton
      icon="select-all"
      :text="t('appbar.buttons.selectAll')"
      :action="selectAll"
    />

    <AppBarButton
      v-if="supportsBulkEdit"
      icon="pencil-plus"
      :text="t('context_menu.bulk_edit')"
      :action="openBulkEdit"
      :disabled="itemsStore.selection.length === 0"
      hotkey="e"
    />

    <AppBarButton
      icon="delete"
      :text="t('common.delete')"
      :action="openDelete"
      :disabled="itemsStore.selection.length === 0"
      color="error"
      hotkey="delete"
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

    <!-- Only the count on the chip; the full wording (with size) is in the tooltip. -->
    <v-chip
      v-if="selectedCount"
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
  </div>
</template>

<script setup lang="ts">
import {computed} from 'vue'
import {useFsBrowseSelection} from '@/stores/fsBrowseSelection'
import {useRoute} from 'vue-router'
import {selectAllMixedGridEntries} from '@/composable/mixedGridSelection'
import {useSelectionFilesize} from '@/composable/useSelectionFilesize'
import {useI18n} from 'vue-i18n'
import {useItemsStore} from '@/stores/items'
import {useAppStore} from '@/stores/app'
import {useDialogsStore} from '@/stores/dialogs'
import {useContextMenu} from '@/stores/contextMenu'
import useItemContextMenu from '@/composable/ItemContextMenu'
import AppBarButton from '@/components/app/appbar/AppBarButton.vue'
import {getReadableFileSize} from '@/services/formatUtils'
import {typedApi} from '@/services/typedApi'
import {setNotification} from '@/services/notificationService'
import {useEventBus} from '@/utils/eventBus'
import type {ContextMenuEntry, MediaItem, Tag} from '@/types/stores'

const fsSelection = useFsBrowseSelection()
const route = useRoute()
const itemsStore = useItemsStore()
const appStore = useAppStore()
const dialogsStore = useDialogsStore()
const contextMenuStore = useContextMenu()
const eventBus = useEventBus()
const {t} = useI18n()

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

/** Full wording for the count chip's tooltip (the chip only shows with a selection). */
const selectedText = computed(() => {
  let text = `${selectedCount.value} ${t('appbar.buttons.selected')}`
  if (selectedSize.value) text += `, ${selectedSize.value}`
  return text
})

function toggleSelect() {
  itemsStore.toggleSelectMode()
}

function openMoreMenu(event: MouseEvent) {
  const rect = (event.currentTarget as HTMLElement | null)?.getBoundingClientRect()
  const x = rect ? rect.left : event.clientX
  const y = rect ? rect.bottom + 4 : event.clientY

  // Markers/playlists only expose delete from the app bar (same as before).
  if (!supportsBulkEdit.value) {
    contextMenuStore.showContextMenu({
      content: [{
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

  contextMenuStore.showContextMenu({
    content: getContextMenu() as ContextMenuEntry[],
    selectionCount: selectedCount.value,
    x,
    y,
    tagMeta: selectionMeta.value,
    targetItemId: Number(item.id) || null,
    detailMedia: itemsStore.type === 'media' ? item as MediaItem : null,
  })
}

function openBulkEdit() {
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

function openMarkDelete() {
  const ids = [...itemsStore.selection]
  const count = ids.length
  dialogsStore.confirm.checkBox = false
  dialogsStore.confirm.checkBox2 = false
  dialogsStore.confirm.checkBox2RequiresPrimary = false
  dialogsStore.confirm.checkBoxText = t('actions.delete_permanently')
  dialogsStore.confirm.checkBox2Text = ''
  dialogsStore.confirm.text = t('markers.delete_selected_confirm', {count})
  dialogsStore.confirm.action = async () => {
    const permanent = Boolean(dialogsStore.confirm.checkBox)
    let deleted = 0
    for (const id of ids) {
      try {
        await typedApi.deleteMark(id, {permanent})
        deleted += 1
      } catch (error) {
        console.warn('Failed deleting mark', id, error)
      }
    }
    itemsStore.clearSelection()
    eventBus.emit('markers:reload')
    if (deleted > 0) {
      setNotification({
        type: 'success',
        title: permanent
          ? t('markers.delete_selected_done', {count: deleted})
          : t('notifications_text.items_moved_to_trash'),
      })
    }
    if (deleted < ids.length) {
      setNotification({
        type: 'warning',
        title: t('markers.delete_selected_failed'),
        text: `${deleted}/${ids.length}`,
      })
    }
  }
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
  dialogsStore.confirm.text = t('playlists.delete_selected_confirm', {count})
  dialogsStore.confirm.action = async () => {
    const permanent = Boolean(dialogsStore.confirm.checkBox)
    let deleted = 0
    for (const id of ids) {
      try {
        if (id < 0) {
          const savedFilterId = Math.abs(id)
          await typedApi.deleteSavedFilter(savedFilterId, {permanent})
        } else {
          await typedApi.deletePlaylist(id, {permanent})
        }
        deleted += 1
      } catch (error) {
        console.warn('Failed deleting playlist', id, error)
      }
    }
    itemsStore.clearSelection()
    eventBus.emit('playlists:reload')
    if (deleted > 0) {
      setNotification({
        type: 'success',
        title: permanent
          ? t('playlists.delete_selected_done', {count: deleted})
          : t('notifications_text.items_moved_to_trash'),
      })
    }
    if (deleted < ids.length) {
      setNotification({
        type: 'warning',
        title: t('playlists.delete_selected_failed'),
        text: `${deleted}/${ids.length}`,
      })
    }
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
.items-selection__count {
  flex-shrink: 0;
  margin-inline-start: 8px;
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
  /* Opaque base so the blurred cards under the app bar don't show through the tonal tint. */
  background-color: rgb(var(--v-theme-surface));
}

.items-selection__count :deep(.v-chip__underlay) {
  opacity: 0.22;
}
</style>
