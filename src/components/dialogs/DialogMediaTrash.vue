<template>
  <v-dialog
    v-if="dialogsStore.mediaTrash.show"
    :model-value="dialogsStore.mediaTrash.show"
    @update:model-value="onDialogToggle"
    width="1080"
    max-width="94vw"
    :fullscreen="xs"
  >
    <v-card rounded="xl" class="media-trash" :class="{'media-trash--fullscreen': xs}">
      <DialogHeader
        :header="t('media_trash.title')"
        :subheader="t('media_trash.subtitle', {days: retentionDays})"
        subheader-wrap
        icon="delete-outline"
        tone="error"
        closable
        @close="close"
      />

      <div class="media-trash__toolbar">
        <v-alert
          v-if="error"
          type="error"
          variant="tonal"
          density="compact"
          class="mb-3"
        >
          {{ error }}
        </v-alert>

        <v-tabs
          v-model="activeKind"
          color="primary"
          density="compact"
          show-arrows
          class="media-trash__tabs"
          :aria-label="t('media_trash.title')"
        >
          <v-tab
            v-for="tab in kindTabs"
            :key="tab.value"
            :value="tab.value"
            class="media-trash__tab"
          >
            <v-icon size="18" :icon="kindIcon(tab.value)" class="me-2" />
            {{ tab.label }}
            <span v-if="counts[tab.value]" class="media-trash__tab-count">{{ counts[tab.value] }}</span>
          </v-tab>
        </v-tabs>

        <div class="media-trash__filters">
          <v-text-field
            v-model="search"
            :placeholder="t('media_trash.search')"
            :aria-label="t('media_trash.search')"
            prepend-inner-icon="mdi-magnify"
            density="compact"
            variant="outlined"
            rounded="lg"
            hide-details
            clearable
            single-line
            class="media-trash__search media-trash__field"
          />
          <v-select
            v-model="batchKey"
            :items="batchOptions"
            item-title="title"
            item-value="value"
            :aria-label="t('media_trash.deleted_when')"
            prepend-inner-icon="mdi-history"
            density="compact"
            variant="outlined"
            rounded="lg"
            hide-details
            single-line
            :menu-props="{contentClass: 'media-trash-menu'}"
            class="media-trash__batch media-trash__field"
          />
        </div>

        <div class="media-trash__actions-bar">
          <div class="media-trash__selection">
            <v-checkbox-btn
              :model-value="allVisibleSelected"
              :indeterminate="someVisibleSelected && !allVisibleSelected"
              :disabled="!visibleItems.length || busy"
              density="compact"
              color="primary"
              :aria-label="t('media_trash.select_all_count', {count: visibleItems.length})"
              @update:model-value="toggleSelectAll"
            />
            <span class="media-trash__selection-label">
              {{ selectedIds.length
                ? t('media_trash.selected_count', {count: selectedIds.length, total: visibleItems.length})
                : t('media_trash.select_all_count', {count: visibleItems.length}) }}
            </span>
            <span v-if="selectedSize" class="media-trash__selection-size">{{ selectedSize }}</span>
            <v-menu location="bottom start" content-class="media-trash-menu">
              <template #activator="{props: menuProps}">
                <v-btn
                  v-bind="menuProps"
                  variant="text"
                  rounded="lg"
                  height="36"
                  append-icon="mdi-chevron-down"
                  class="ms-2 media-trash__btn"
                  :disabled="!visibleItems.length || busy"
                >
                  {{ t('media_trash.selection') }}
                </v-btn>
              </template>
              <v-list density="compact" min-width="200">
                <v-list-item prepend-icon="mdi-checkbox-multiple-marked-outline" :title="t('media_trash.select_all_count', {count: visibleItems.length})" @click="selectVisible(true)" />
                <v-list-item prepend-icon="mdi-checkbox-multiple-blank-outline" :title="t('media_trash.clear_selection')" :disabled="!selected.size" @click="clearSelection" />
                <v-list-item prepend-icon="mdi-swap-horizontal" :title="t('media_trash.invert_selection')" @click="invertSelection" />
              </v-list>
            </v-menu>
          </div>
          <div class="media-trash__bulk">
            <!-- One chunk is 500 items: smaller actions finish before a counter would help. -->
            <template v-if="progress && progress.total > 500">
              <span class="text-body-2 text-medium-emphasis" aria-live="polite">{{ progress.done }} / {{ progress.total }}</span>
              <v-btn
                variant="text"
                rounded="lg"
                height="36"
                class="media-trash__btn"
                prepend-icon="mdi-stop"
                :disabled="stopRequested"
                @click="stopRequested = true"
              >
                {{ t('common.stop') }}
              </v-btn>
            </template>
            <v-btn
              color="primary"
              variant="flat"
              rounded="lg"
              height="36"
              class="media-trash__btn"
              prepend-icon="mdi-restore"
              :disabled="!selectedIds.length || busy"
              :loading="busy && busyAction === 'restore'"
              @click="restoreSelected"
            >
              {{ selectedIds.length ? t('media_trash.restore_count', {count: selectedIds.length}) : t('media_trash.restore') }}
            </v-btn>
            <v-btn
              color="error"
              variant="tonal"
              rounded="lg"
              height="36"
              class="media-trash__btn"
              prepend-icon="mdi-delete-forever"
              :disabled="!selectedIds.length || busy"
              :loading="busy && busyAction === 'purge'"
              @click="confirmPurgeSelected"
            >
              {{ selectedIds.length ? t('media_trash.purge_count', {count: selectedIds.length}) : t('media_trash.purge_selected') }}
            </v-btn>
            <v-divider v-if="!smAndDown" vertical class="mx-1 media-trash__bulk-divider" />
            <v-btn
              v-if="!smAndDown"
              color="error"
              variant="text"
              rounded="lg"
              height="36"
              class="media-trash__btn"
              prepend-icon="mdi-delete-sweep"
              :disabled="!kindItems.length || busy"
              @click="confirmEmptyTrash"
            >
              {{ t('media_trash.empty_trash') }}
            </v-btn>
            <!-- Narrow windows: keep the row on one line by moving the rare action into a menu. -->
            <v-menu v-else location="bottom end" content-class="media-trash-menu">
              <template #activator="{props: menuProps}">
                <v-btn
                  v-bind="menuProps"
                  icon="mdi-dots-vertical"
                  variant="text"
                  density="comfortable"
                  :aria-label="t('media_trash.empty_trash')"
                  :disabled="busy"
                />
              </template>
              <v-list density="compact" min-width="200">
                <v-list-item
                  prepend-icon="mdi-delete-sweep"
                  base-color="error"
                  :title="t('media_trash.empty_trash')"
                  :disabled="!kindItems.length"
                  @click="confirmEmptyTrash"
                />
              </v-list>
            </v-menu>
          </div>
        </div>
      </div>

      <v-progress-linear
        :active="loading"
        indeterminate
        color="primary"
        height="2"
      />

      <div class="media-trash__body">
        <div
          v-if="!loading && !visibleItems.length"
          class="media-trash__empty text-center pa-6"
        >
          <v-img
            src="/images/no-data.svg"
            max-height="112"
            class="mx-auto mb-2"
            contain
          />
          <div class="text-subtitle-2 mt-2">{{ kindItems.length ? t('media_trash.nothing_matches') : t('media_trash.empty') }}</div>
        </div>

        <v-virtual-scroll
          v-else
          :items="listRows"
          item-key="key"
          :item-height="ROW_HEIGHT"
          height="100%"
          class="media-trash__list"
          @scroll.passive="onListScroll"
        >
          <template #default="{item: row}">
            <TrashBatchHeader
              v-if="row.type === 'batch'"
              class="media-trash__list-row"
              v-bind="batchHeaderProps(row)"
              @toggle="toggleBatch(row.ids)"
              @restore="restoreItems(batchItems(row.ids))"
              @purge="confirmPurgeItems(batchItems(row.ids))"
            />
            <div
              v-else
              class="media-trash__row media-trash__list-row"
              :class="{'media-trash__row--selected': selected.has(row.key)}"
              @click="onRowClick(row.item, $event)"
            >
              <v-checkbox-btn
                :model-value="selected.has(row.key)"
                density="compact"
                color="primary"
                class="flex-grow-0"
                :aria-label="itemLabel(row.item)"
                @click.stop="onRowClick(row.item, $event)"
              />
              <div class="media-trash__thumb" aria-hidden="true">
                <v-img
                  v-if="thumbUrl(row.item)"
                  :src="thumbUrl(row.item)!"
                  cover
                  class="media-trash__thumb-img"
                  @error="onThumbError(row.item)"
                >
                  <template #placeholder>
                    <div class="media-trash__thumb-fallback">
                      <v-icon size="18" :icon="kindIcon(row.item.kind, row.item.mediaTypeId)" />
                    </div>
                  </template>
                  <template #error>
                    <div class="media-trash__thumb-fallback">
                      <v-icon size="18" :icon="kindIcon(row.item.kind, row.item.mediaTypeId)" />
                    </div>
                  </template>
                </v-img>
                <div v-else class="media-trash__thumb-fallback">
                  <v-icon size="18" :icon="kindIcon(row.item.kind, row.item.mediaTypeId)" />
                </div>
              </div>
              <div class="media-trash__meta">
                <div class="media-trash__name text-truncate" :title="itemLabel(row.item)">
                  {{ itemLabel(row.item) }}
                </div>
                <div
                  v-if="row.item.originalPath || row.item.path"
                  class="media-trash__path"
                  :title="trashDisplayPath(row.item.originalPath || row.item.path)"
                >
                  <v-icon
                    size="12"
                    :icon="sourceIcon(row.item.originalPath || row.item.path)"
                    class="media-trash__path-icon"
                  />
                  <span class="text-truncate">{{ trashDisplayPath(row.item.originalPath || row.item.path) }}</span>
                </div>
              </div>
              <div class="media-trash__info">
                <span v-if="row.item.filesize" class="media-trash__size">{{ getReadableFileSize(row.item.filesize) }}</span>
                <span
                  class="media-trash__days"
                  :class="{'media-trash__days--soon': isExpiringSoon(row.item.deletedAt)}"
                  :title="formatDateTime(row.item.deletedAt)"
                >
                  {{ daysLeftLabel(row.item.deletedAt) }}
                </span>
                <span v-if="row.item.purgeFile" class="media-trash__purge-file">{{ t('media_trash.purge_file_hint') }}</span>
              </div>
              <div class="media-trash__row-actions" @click.stop>
                <v-btn
                  size="x-small"
                  variant="text"
                  color="primary"
                  icon="mdi-restore"
                  :aria-label="t('media_trash.restore')"
                  v-tooltip:top="t('media_trash.restore')"
                  :disabled="busy"
                  @click="restoreItems([row.item])"
                />
                <v-btn
                  size="x-small"
                  variant="text"
                  color="error"
                  icon="mdi-delete-forever"
                  :aria-label="t('media_trash.purge')"
                  v-tooltip:top="t('media_trash.purge')"
                  :disabled="busy"
                  @click="confirmPurgeItems([row.item])"
                />
              </div>
            </div>
          </template>
        </v-virtual-scroll>
        <!-- The current operation's header stays visible while its rows scroll by. -->
        <TrashBatchHeader
          v-if="pinnedBatch && visibleItems.length"
          class="media-trash__pinned"
          pinned
          v-bind="batchHeaderProps(pinnedBatch)"
          @toggle="toggleBatch(pinnedBatch.ids)"
          @restore="restoreItems(batchItems(pinnedBatch.ids))"
          @purge="confirmPurgeItems(batchItems(pinnedBatch.ids))"
        />
      </div>

      <div class="media-trash__footer text-caption text-medium-emphasis">
        <span class="hint-pointer">{{ t('media_trash.selection_hint') }}</span>
        <span class="hint-touch">{{ t('media_trash.selection_hint_touch') }}</span>
      </div>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import {computed, onBeforeUnmount, onMounted, ref, watch} from 'vue'
import {useDisplay} from 'vuetify'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {useDialogsStore} from '@/stores/dialogs'
import {useItemsListSync} from '@/composable/itemsListSync'
import {notifyTrashRestored} from '@/services/missingMediaService'
import {typedApi} from '@/services/typedApi'
import {buildLocalFileUrl} from '@/services/fileService'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import TrashBatchHeader from '@/components/dialogs/TrashBatchHeader.vue'
import {getMediaDeleteAssetFolder} from '@/utils/mediaType'
import {resolveMediaThumbDisplayUrl, resolveTagThumbDisplayUrl} from '@/utils/thumbSource'
import {getMarkImagePath} from '@/utils/markThumb'
import {runTrashChunks} from '@/utils/trashChunks'
import {groupTrashBatches, loadAllTrashPages, matchesTrashSearch, rangeBetween, trashDisplayPath, trashPathParts, type TrashPathSource} from '@/utils/trashBatches'
import {recapIntlLocale} from '@/utils/yearRecap'
import {getReadableFileSize} from '@/services/formatUtils'

type TrashKind = 'media' | 'tag' | 'mark' | 'playlist' | 'savedFilter'

type TrashItem = {
  kind: TrashKind
  id: number
  name: string | null
  basename?: string | null
  path?: string | null
  originalPath?: string | null
  mediaTypeId?: number | null
  deletedAt: string
  purgeFile?: boolean
  filesize?: number | null
  metaId?: number | null
  mediaId?: number | null
}

const {t, locale} = useI18n()
const {xs, smAndDown} = useDisplay()
const appStore = useAppStore()
const dialogsStore = useDialogsStore()

const items = ref<TrashItem[]>([])
const retentionDays = ref(30)
const loading = ref(false)
const busy = ref(false)
const error = ref('')
const selected = ref(new Set<string>())
const activeKind = ref<TrashKind>('media')
const busyAction = ref<'restore' | 'purge' | null>(null)
const progress = ref<{done: number; total: number} | null>(null)
const stopRequested = ref(false)
const search = ref<string | null>('')
const batchKey = ref<string>('all')
/** Shift+click range anchor. */
const anchorKey = ref<string | null>(null)
const failedThumbs = ref(new Set<string>())

const kindTabs = computed(() => [
  {value: 'media' as const, label: t('media_trash.kind_media')},
  {value: 'tag' as const, label: t('media_trash.kind_tag')},
  {value: 'mark' as const, label: t('media_trash.kind_mark')},
  {value: 'playlist' as const, label: t('media_trash.kind_playlist')},
  {value: 'savedFilter' as const, label: t('media_trash.kind_saved_filter')},
])

function kindIcon(kind: TrashKind, mediaTypeId?: number | null) {
  if (kind === 'media') {
    const mediaType = appStore.mediaTypes?.find((entry) => entry.id === mediaTypeId)
    const folder = getMediaDeleteAssetFolder(mediaType)
    if (folder === 'images') return 'mdi-image-outline'
    if (folder === 'audios') return 'mdi-music-note-outline'
    if (folder === 'comics') return 'mdi-book-open-page-variant-outline'
    return 'mdi-movie-outline'
  }
  switch (kind) {
    case 'tag': return 'mdi-tag-outline'
    case 'mark': return 'mdi-tooltip-outline'
    case 'playlist': return 'mdi-format-list-bulleted'
    case 'savedFilter': return 'mdi-filter-outline'
    default: return 'mdi-movie-outline'
  }
}

function thumbUrl(item: TrashItem): string | null {
  const key = itemKey(item)
  if (failedThumbs.value.has(key)) return null

  if (item.kind === 'media') {
    if (!appStore.mediaPath) return null
    const mediaType = appStore.mediaTypes?.find((entry) => entry.id === item.mediaTypeId)
    const folder = getMediaDeleteAssetFolder(mediaType) || 'videos'
    return resolveMediaThumbDisplayUrl(appStore.mediaPath, folder, item.id, 'thumbs', {maxEdge: 160})
  }

  if (item.kind === 'tag') {
    if (!appStore.dbPath || item.metaId == null) return null
    return resolveTagThumbDisplayUrl({
      dbPath: appStore.dbPath,
      metaId: item.metaId,
      tagId: item.id,
      type: 'main',
    })
  }

  if (item.kind === 'mark') {
    if (!appStore.mediaPath) return null
    return buildLocalFileUrl(getMarkImagePath(appStore.mediaPath, item.id))
  }

  return null
}

function onThumbError(item: TrashItem) {
  const key = itemKey(item)
  if (failedThumbs.value.has(key)) return
  const next = new Set(failedThumbs.value)
  next.add(key)
  failedThumbs.value = next
}

const counts = computed(() => {
  const next: Record<TrashKind, number> = {
    media: 0,
    tag: 0,
    mark: 0,
    playlist: 0,
    savedFilter: 0,
  }
  for (const item of items.value) next[item.kind] += 1
  return next
})

const allVisibleSelected = computed(() =>
  visibleItems.value.length > 0 && selectedIds.value.length === visibleItems.value.length)
const someVisibleSelected = computed(() => selectedIds.value.length > 0)

const kindItems = computed(() => items.value.filter((item) => item.kind === activeKind.value))

/** Deletion batches of the current tab: one entry per bulk delete (or single delete). */
const batches = computed(() => groupTrashBatches(kindItems.value))

const sizeById = computed(() => new Map(kindItems.value.map((item) => [item.id, item.filesize || 0])))

const batchOptions = computed(() => [
  {value: 'all', title: t('media_trash.deleted_any', {count: kindItems.value.length})},
  ...batches.value.map((batch) => {
    const size = batch.ids.reduce((sum, id) => sum + (Number(sizeById.value.get(id)) || 0), 0)
    const details = [t('media_trash.batch_items', {count: batch.ids.length}), size ? getReadableFileSize(size) : '']
      .filter(Boolean).join(' · ')
    return {
      value: batch.key,
      title: t('media_trash.deleted_batch', {date: formatDateTime(batch.startedAt), count: details}),
    }
  }),
])

const batchIdSet = computed(() => {
  if (batchKey.value === 'all') return null
  const batch = batches.value.find((entry) => entry.key === batchKey.value)
  return new Set(batch?.ids || [])
})

const visibleItems = computed(() => {
  const ids = batchIdSet.value
  const query = search.value || ''
  return kindItems.value.filter((item) => (!ids || ids.has(item.id)) && matchesTrashSearch(item, query))
})

watch(activeKind, () => {
  batchKey.value = 'all'
  anchorKey.value = null
})
watch(batches, (list) => {
  if (batchKey.value !== 'all' && !list.some((batch) => batch.key === batchKey.value)) batchKey.value = 'all'
})

const selectedIds = computed(() =>
  visibleItems.value
    .filter((item) => selected.value.has(itemKey(item)))
    .map((item) => item.id),
)

function itemKey(item: Pick<TrashItem, 'kind' | 'id'>) {
  return `${item.kind}:${item.id}`
}

function itemLabel(item: TrashItem) {
  return item.name || item.basename || trashDisplayPath(item.originalPath || item.path) || `#${item.id}`
}

function daysLeftLabel(deletedAt: string) {
  const deletedMs = Date.parse(deletedAt)
  if (!Number.isFinite(deletedMs)) return ''
  const expiresAt = deletedMs + retentionDays.value * 86400000
  const days = Math.max(0, Math.ceil((expiresAt - Date.now()) / 86400000))
  return t('media_trash.days_left', {days})
}

const selectedSize = computed(() => {
  let bytes = 0
  for (const item of visibleItems.value) {
    if (item.filesize && selected.value.has(itemKey(item))) bytes += item.filesize
  }
  return bytes > 0 ? getReadableFileSize(bytes) : ''
})

const intlLocale = computed(() => recapIntlLocale(String(locale.value)))

function formatDateTime(value: string) {
  const ms = Date.parse(value)
  if (!Number.isFinite(ms)) return ''
  return new Date(ms).toLocaleString(intlLocale.value, {dateStyle: 'medium', timeStyle: 'short'})
}

const SOURCE_ICONS: Record<TrashPathSource, string> = {
  local: 'mdi-folder-outline',
  nas: 'mdi-nas',
  gdrive: 'mdi-google-drive',
  onedrive: 'mdi-microsoft-onedrive',
  dropbox: 'mdi-dropbox',
  sftp: 'mdi-server-network',
  ftp: 'mdi-server-network',
  webdav: 'mdi-cloud-outline',
  web: 'mdi-web',
  other: 'mdi-link-variant',
}

function sourceIcon(value: string | null | undefined) {
  return SOURCE_ICONS[trashPathParts(value).source]
}

function isExpiringSoon(deletedAt: string) {
  const ms = Date.parse(deletedAt)
  if (!Number.isFinite(ms)) return false
  return ms + retentionDays.value * 86400000 - Date.now() < 3 * 86400000
}

/**
 * Header rows and item rows share one fixed height: the virtual list then positions every row
 * arithmetically, with no measuring, and the pinned header can be found from scrollTop alone.
 */
const ROW_HEIGHT = 52

type BatchRow = {type: 'batch'; key: string; startedAt: string; ids: number[]; size: number}
type ListRow = BatchRow | {type: 'item'; key: string; item: TrashItem; batchRow: number}

/** Visible items under one header per delete operation, newest operation first. */
const listRows = computed<ListRow[]>(() => {
  const byId = new Map(visibleItems.value.map((item) => [item.id, item]))
  const rows: ListRow[] = []
  for (const batch of groupTrashBatches(visibleItems.value)) {
    const entries = batch.ids
      .map((id) => byId.get(id))
      .filter((item): item is TrashItem => Boolean(item))
      .sort((a, b) => String(b.deletedAt).localeCompare(String(a.deletedAt)) || b.id - a.id)
    const size = entries.reduce((sum, item) => sum + (Number(item.filesize) || 0), 0)
    const batchRow = rows.length
    rows.push({type: 'batch', key: `batch:${batch.key}`, startedAt: batch.startedAt, ids: entries.map((item) => item.id), size})
    for (const item of entries) rows.push({type: 'item', key: itemKey(item), item, batchRow})
  }
  return rows
})

/** Item keys in display order, for Shift+click ranges. */
const orderedKeys = computed(() => listRows.value.flatMap((row) => row.type === 'item' ? [row.key] : []))

const listScrollTop = ref(0)

function onListScroll(event: Event) {
  listScrollTop.value = (event.target as HTMLElement | null)?.scrollTop ?? 0
}

/** Header of the operation whose rows are at the top, once its own header has scrolled away. */
const pinnedBatch = computed<BatchRow | null>(() => {
  if (listScrollTop.value <= 0) return null
  const top = listRows.value[Math.floor(listScrollTop.value / ROW_HEIGHT)]
  if (!top) return null
  const header = top.type === 'batch' ? top : listRows.value[top.batchRow]
  if (!header || header.type !== 'batch') return null
  // The header row itself is still (mostly) on screen: no copy needed.
  if (top === header && listScrollTop.value % ROW_HEIGHT < ROW_HEIGHT / 2) return null
  return header
})

watch([activeKind, batchKey, search], () => { listScrollTop.value = 0 })

function batchHeaderProps(row: BatchRow) {
  return {
    title: formatDateTime(row.startedAt),
    meta: [t('media_trash.batch_items', {count: row.ids.length}), row.size ? getReadableFileSize(row.size) : '']
      .filter(Boolean).join(' · '),
    count: row.ids.length,
    state: batchState(row.ids),
    disabled: busy.value,
  }
}

function batchItems(ids: number[]) {
  const wanted = new Set(ids)
  return visibleItems.value.filter((item) => wanted.has(item.id))
}

function batchState(ids: number[]): 'all' | 'some' | 'none' {
  let count = 0
  for (const id of ids) if (selected.value.has(`${activeKind.value}:${id}`)) count++
  return count === 0 ? 'none' : count === ids.length ? 'all' : 'some'
}

function toggleBatch(ids: number[]) {
  const select = batchState(ids) !== 'all'
  const next = new Set(selected.value)
  for (const id of ids) {
    const key = `${activeKind.value}:${id}`
    if (select) next.add(key)
    else next.delete(key)
  }
  selected.value = next
}

function toggleSelect(item: TrashItem) {
  const key = itemKey(item)
  const next = new Set(selected.value)
  if (next.has(key)) next.delete(key)
  else next.add(key)
  selected.value = next
}

function toggleSelectAll() {
  selectVisible(!allVisibleSelected.value)
}

function selectVisible(select: boolean) {
  const next = new Set(selected.value)
  for (const item of visibleItems.value) {
    if (select) next.add(itemKey(item))
    else next.delete(itemKey(item))
  }
  selected.value = next
}

function clearSelection() {
  selected.value = new Set()
  anchorKey.value = null
}

function invertSelection() {
  const next = new Set(selected.value)
  for (const item of visibleItems.value) {
    const key = itemKey(item)
    if (next.has(key)) next.delete(key)
    else next.add(key)
  }
  selected.value = next
}

/** Click toggles one row; Shift+click selects the range from the last clicked row. */
function onRowClick(item: TrashItem, event: MouseEvent | KeyboardEvent) {
  const key = itemKey(item)
  if (event.shiftKey && anchorKey.value) {
    const range = rangeBetween(orderedKeys.value, anchorKey.value, key)
    const next = new Set(selected.value)
    for (const entry of range) next.add(entry)
    selected.value = next
    return
  }
  toggleSelect(item)
  anchorKey.value = key
}

/** Cmd/Ctrl+A selects everything shown, unless the user is typing in the search box. */
function onKeyDown(event: KeyboardEvent) {
  if (!(event.metaKey || event.ctrlKey) || event.key.toLowerCase() !== 'a') return
  const target = event.target as HTMLElement | null
  if (target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable)) return
  event.preventDefault()
  selectVisible(true)
}

function close() {
  dialogsStore.closeMediaTrash()
}

function onDialogToggle(value: boolean) {
  if (!value) close()
}

async function refresh() {
  loading.value = true
  error.value = ''
  try {
    await Promise.all([
      typedApi.purgeExpiredMediaTrash().catch(() => null),
      typedApi.purgeExpiredTagTrash().catch(() => null),
      typedApi.purgeExpiredMarkTrash().catch(() => null),
      typedApi.purgeExpiredPlaylistTrash().catch(() => null),
      typedApi.purgeExpiredSavedFilterTrash().catch(() => null),
    ])

    let retention = 0
    const keepRetention = <T extends {items?: unknown[]; count?: number; retentionDays?: number}>(data: T) => {
      if (!retention && data.retentionDays) retention = Number(data.retentionDays)
      return {items: (data.items || []) as NonNullable<T['items']>, count: Number(data.count) || 0}
    }
    const [media, tags, marks, playlists, savedFilters] = await Promise.all([
      loadAllTrashPages(async (offset, limit) => keepRetention((await typedApi.listMediaTrash({limit, offset})).data)),
      loadAllTrashPages(async (offset, limit) => keepRetention((await typedApi.listTagTrash({limit, offset})).data)),
      loadAllTrashPages(async (offset, limit) => keepRetention((await typedApi.listMarkTrash({limit, offset})).data)),
      loadAllTrashPages(async (offset, limit) => keepRetention((await typedApi.listPlaylistTrash({limit, offset})).data)),
      loadAllTrashPages(async (offset, limit) => keepRetention((await typedApi.listSavedFilterTrash({limit, offset})).data)),
    ])

    const mediaItems: TrashItem[] = media.items.map((item) => ({
      kind: 'media',
      id: item.id,
      name: item.name,
      basename: item.basename,
      path: item.path,
      originalPath: item.originalPath,
      mediaTypeId: item.mediaTypeId,
      deletedAt: item.deletedAt,
      purgeFile: item.purgeFile,
      filesize: item.filesize,
    }))
    const tagItems: TrashItem[] = tags.items.map((item) => ({
      ...item,
      kind: 'tag',
    }))
    const markItems: TrashItem[] = marks.items.map((item) => ({
      ...item,
      kind: 'mark',
    }))
    const playlistItems: TrashItem[] = playlists.items.map((item) => ({
      ...item,
      kind: 'playlist',
    }))
    const filterItems: TrashItem[] = savedFilters.items.map((item) => ({
      ...item,
      kind: 'savedFilter',
    }))

    items.value = [...mediaItems, ...tagItems, ...markItems, ...playlistItems, ...filterItems]
      .sort((a, b) => String(b.deletedAt).localeCompare(String(a.deletedAt)))

    retentionDays.value = retention || 30
    selected.value = new Set()
    failedThumbs.value = new Set()
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err)
  } finally {
    loading.value = false
  }
}

function restoreItems(targets: TrashItem[]) {
  return processItems(targets, 'restore', {
    media: async body => {
      const response = await typedApi.restoreMediaTrash(body)
      const restored = response.data?.restoredIds
      if (Array.isArray(restored) && restored.length) {
        useItemsListSync().getItemsFromDb({type: 'media'})
        notifyTrashRestored(restored.map(Number))
      }
      return response
    },
    tag: body => typedApi.restoreTagTrash(body),
    mark: body => typedApi.restoreMarkTrash(body),
    playlist: body => typedApi.restorePlaylistTrash(body),
    savedFilter: body => typedApi.restoreSavedFilterTrash(body),
  })
}

function purgeItems(targets: TrashItem[]) {
  return processItems(targets, 'purge', {
    media: body => typedApi.purgeMediaTrash(body),
    tag: body => typedApi.purgeTagTrash(body),
    mark: body => typedApi.purgeMarkTrash(body),
    playlist: body => typedApi.purgePlaylistTrash(body),
    savedFilter: body => typedApi.purgeSavedFilterTrash(body),
  })
}

async function processItems(
  targets: TrashItem[],
  action: 'restore' | 'purge',
  actions: Record<TrashKind, (body: {ids: number[]}) => Promise<unknown>>,
) {
  if (!targets.length || busy.value) return
  busy.value = true
  busyAction.value = action
  stopRequested.value = false
  progress.value = {done: 0, total: targets.length}
  error.value = ''
  try {
    const result = await runTrashChunks(groupByKind(targets), actions, {
      onProgress: done => { progress.value = {done, total: targets.length} },
      shouldStop: () => stopRequested.value,
    })
    // Refresh in every case: the chunks before a failure or a stop did go through.
    await refresh()
    // Items another tab has already restored are gone from the list and need no explanation.
    const listed = new Set(items.value.map(itemKey))
    const blocked = result.blocked.map(item => itemKey(item)).filter(key => listed.has(key))
    if (result.failed.length || blocked.length) {
      const left = new Set([...result.failed.map(item => itemKey(item)), ...blocked])
      selected.value = new Set([...listed].filter(key => left.has(key)))
      const messages: string[] = []
      if (result.failed.length) {
        const reason = result.error instanceof Error ? result.error.message : String(result.error)
        messages.push(`${t('media_trash.partial', {count: result.failed.length})} ${reason}`)
      }
      if (blocked.length) messages.push(t('media_trash.restore_blocked', {count: blocked.length}))
      error.value = messages.join(' ')
    }
  } finally {
    busy.value = false
    busyAction.value = null
    progress.value = null
  }
}

function groupByKind(targets: TrashItem[]) {
  const next: Record<TrashKind, number[]> = {
    media: [],
    tag: [],
    mark: [],
    playlist: [],
    savedFilter: [],
  }
  for (const item of targets) next[item.kind].push(item.id)
  return next
}

function restoreSelected() {
  void restoreItems(visibleItems.value.filter((item) => selected.value.has(itemKey(item))))
}

function confirmPurgeItems(targets: TrashItem[]) {
  dialogsStore.confirm.variant = 'delete'
  dialogsStore.confirm.confirmText = t('common.delete_count', {count: targets.length})
  dialogsStore.confirm.text = t('media_trash.purge_confirm_count', {count: targets.length})
  dialogsStore.confirm.checkBoxText = ''
  dialogsStore.confirm.checkBox2Text = ''
  dialogsStore.confirm.action = () => { void purgeItems(targets) }
  dialogsStore.confirm.show = true
}

function confirmPurgeSelected() {
  confirmPurgeItems(visibleItems.value.filter((item) => selected.value.has(itemKey(item))))
}

function confirmEmptyTrash() {
  dialogsStore.confirm.variant = 'delete'
  // "Empty trash" means the whole tab, not just what search or the batch filter shows.
  const targets = [...kindItems.value]
  dialogsStore.confirm.confirmText = t('common.delete_count', {count: targets.length})
  dialogsStore.confirm.text = t('media_trash.purge_confirm_count', {count: targets.length})
  dialogsStore.confirm.checkBoxText = ''
  dialogsStore.confirm.checkBox2Text = ''
  dialogsStore.confirm.action = () => {
    void purgeItems(targets)
  }
  dialogsStore.confirm.show = true
}

onMounted(() => {
  void refresh()
  window.addEventListener('keydown', onKeyDown)
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeyDown)
})
</script>

<style scoped>
/* Header, toolbar and footer stay put; only the list scrolls. */
.media-trash {
  display: flex;
  flex-direction: column;
  overflow: hidden !important;
}

.media-trash--fullscreen {
  height: 100%;
}

.media-trash > :deep(*) {
  flex-shrink: 0;
}

.media-trash__toolbar {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 16px 20px 12px;
  border-bottom: 1px solid rgba(var(--v-theme-on-surface), .08);
}

.media-trash__tabs {
  align-self: flex-start;
  max-width: 100%;
}

.media-trash__tab {
  min-width: 0;
  padding: 0 14px;
  font-size: .875rem;
  font-weight: 500;
  letter-spacing: 0;
  text-transform: none;
}

.media-trash__tab-count {
  margin-left: 8px;
  padding: 0 7px;
  border-radius: 999px;
  font-size: .75rem;
  font-weight: 600;
  line-height: 20px;
  background: rgba(var(--v-theme-primary), .14);
  color: rgb(var(--v-theme-primary));
}

/* One control height across the toolbar: chips, fields and buttons are all 36px. */
.media-trash__field :deep(.v-field) {
  font-size: .875rem;
}

.media-trash__field :deep(.v-field__input) {
  min-height: 36px;
  padding-top: 6px;
  padding-bottom: 6px;
}

.media-trash__field :deep(.v-field__prepend-inner),
.media-trash__field :deep(.v-field__append-inner),
.media-trash__field :deep(.v-field__clearable) {
  align-items: center;
  padding-top: 0;
}

.media-trash__field :deep(.v-field__prepend-inner > .v-icon) {
  font-size: 18px;
}

.media-trash__btn {
  font-size: .875rem;
  letter-spacing: 0;
  text-transform: none;
}

.media-trash__filters {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 12px;
}

.media-trash__search {
  flex: 1 1 280px;
  min-width: 200px;
}

.media-trash__batch {
  flex: 0 1 320px;
  min-width: 240px;
}

.media-trash__actions-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 8px 16px;
  min-height: 36px;
}

.media-trash__selection {
  display: flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
}

.media-trash__selection-label {
  font-size: .875rem;
  white-space: nowrap;
}

.media-trash__selection-size {
  margin-left: 6px;
  font-size: .75rem;
  color: rgba(var(--v-theme-on-surface), .6);
  white-space: nowrap;
}

.media-trash__bulk {
  display: flex;
  align-items: center;
  gap: 8px;
}

.media-trash__bulk-divider {
  height: 24px;
  align-self: center;
}

/* An explicit height: the dialog card does not give the list a definite height to fill. */
.media-trash .media-trash__body {
  position: relative;
  flex: 1 1 auto;
  height: min(58vh, 620px);
  min-height: 220px;
  overflow: hidden;
}

.media-trash--fullscreen .media-trash__body {
  height: auto;
  flex: 1 1 0;
}

/* No vertical padding: row N starts at N * ROW_HEIGHT, which the pinned header relies on. */
.media-trash__list {
  position: absolute;
  inset: 0;
  padding: 0 12px;
}

.media-trash__list-row {
  height: 52px; /* = ROW_HEIGHT */
}

.media-trash__pinned {
  position: absolute;
  top: 0;
  right: 12px;
  left: 12px;
  z-index: 1;
  height: 52px;
  background: rgb(var(--v-theme-surface));
}

.media-trash__empty {
  margin: 12px;
  border: 1px dashed rgba(var(--v-theme-on-surface), .16);
  border-radius: 12px;
}

.media-trash__row {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 0 8px;
  border-radius: 8px;
  cursor: pointer;
  user-select: none;
}

.media-trash__row:hover {
  background: rgba(var(--v-theme-on-surface), .04);
}

.media-trash__row--selected,
.media-trash__row--selected:hover {
  background: rgba(var(--v-theme-primary), .08);
}

.media-trash__thumb {
  flex: 0 0 64px;
  width: 64px;
  height: 36px;
  border-radius: 5px;
  overflow: hidden;
  background: rgba(var(--v-theme-on-surface), .06);
}

.media-trash__thumb-img {
  width: 100%;
  height: 100%;
}

.media-trash__thumb-fallback {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 100%;
  height: 100%;
  color: rgba(var(--v-theme-on-surface), .45);
}

.media-trash__meta {
  flex: 1 1 auto;
  min-width: 0;
  line-height: 1.3;
}

.media-trash__name {
  font-size: .875rem;
  font-weight: 600;
}

.media-trash__path {
  display: flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
  margin-top: 2px;
  font-size: .75rem;
  color: rgba(var(--v-theme-on-surface), .55);
}

.media-trash__path-icon {
  flex: 0 0 auto;
  opacity: .8;
}

.media-trash__info {
  display: flex;
  flex: 0 0 auto;
  align-items: center;
  gap: 10px;
  font-size: .75rem;
  color: rgba(var(--v-theme-on-surface), .6);
  white-space: nowrap;
}

.media-trash__size {
  min-width: 64px;
  text-align: right;
  font-variant-numeric: tabular-nums;
}

.media-trash__days {
  min-width: 72px;
  text-align: right;
}

.media-trash__days--soon,
.media-trash__purge-file {
  color: rgb(var(--v-theme-error));
}

.media-trash__row-actions {
  display: flex;
  flex: 0 0 auto;
  opacity: 0;
  transition: opacity .15s;
}

.media-trash__row:hover .media-trash__row-actions,
.media-trash__row--selected .media-trash__row-actions,
.media-trash__row-actions:focus-within {
  opacity: 1;
}

.media-trash__footer {
  padding: 8px 20px;
  border-top: 1px solid rgba(var(--v-theme-on-surface), .08);
}

@media (hover: none) {
  .media-trash__row-actions {
    opacity: 1;
  }
}

@media (max-width: 700px) {
  .media-trash__size {
    display: none;
  }
}
</style>

<style>
/* Menus are teleported out of the dialog, so scoped styles miss them: match the toolbar's scale. */
.media-trash-menu .v-list {
  padding: 4px;
}

.media-trash-menu .v-list-item {
  min-height: 34px !important;
  padding: 0 10px !important;
  border-radius: 6px;
}

.media-trash-menu .v-list-item-title {
  font-size: .875rem;
  line-height: 1.25;
}

.media-trash-menu .v-list-item__prepend > .v-icon {
  font-size: 18px;
}

.media-trash-menu .v-list-item__prepend .v-list-item__spacer {
  width: 10px;
}
</style>
