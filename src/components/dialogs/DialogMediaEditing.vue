<template>
  <EditDialogShell
    :show="dialogsStore.mediaEditing.show"
    :subheader="fileName"
    :breadcrumbs="currentMediaType?.name ? [currentMediaType.name] : []"
    :dirty="formDirty"
    :loading="saving"
    :buttons="buttons"
    :persistent="keepDialogOpen"
    v-model:unsaved-confirm="unsavedConfirm"
    @visibility-change="onDialogVisibilityChange"
    @request-close="requestClose"
    @discard="forceClose"
  >
        <EditPinnedMetaValues
          v-if="media"
          :key="media.id"
          layout="hero"
          v-model:hide-media-panel="mediaPanelHidden"
          @close="requestClose"
          @dirty-change="formDirty = $event"
          :media="media"
          ref="editingComponent"
        >
          <template #files>
            <MediaFiles v-if="media" ref="mediaFiles" :media="media" @path-change="editingComponent?.syncMediaFile?.($event)" />
          </template>
          <template #after-overview>
            <MediaMarks v-if="isVideoMedia && media" :media-id="media.id" :video-path="media.path" class="mt-2" />
          </template>
          <template v-if="!isAudioMedia && !isTextMedia && !isComicMedia && (isVideoMedia || thumb)" #rail-media>
            <EditDialogMediaPanel
              rail
              mode="media"
              :is-video-media="isVideoMedia"
              :media="media"
              :is-file-exists="isFileExists"
              :image-src="thumb ?? undefined"
              :image-path="imgPath ?? undefined"
              :cropper-options="cropperOps"
              :min-width="500"
              @edited="onImageEdited"
            />
          </template>
          <template #rail>
            <EditDialogHistoryAction entity-type="media" :entity-id="Number(media?.id)" placement="rail" :disabled="formDirty" @restored="requestClose" />
            <EditDialogQuickAction icon="mdi-file-cog-outline" :label="t('originals.title')" placement="rail" @click="mediaFiles?.open()" />
          </template>
          <template #media>
            <EditDialogMediaPanel
              v-if="isImageMedia"
              mode="media"
              :image-src="thumb ?? undefined"
              :image-path="imgPath ?? undefined"
              :cropper-options="cropperOps"
              :min-width="500"
              @edited="onImageEdited"
            />
            <v-sheet
              v-else-if="isAudioMedia"
              color="grey-darken-3"
              rounded="lg"
              class="d-flex align-center justify-center"
              min-height="240"
            >
              <v-icon size="72" color="grey">mdi-music</v-icon>
            </v-sheet>
            <v-sheet
              v-else-if="isTextMedia"
              color="grey-darken-3"
              rounded="lg"
              class="d-flex align-center justify-center"
              min-height="240"
            >
              <v-icon size="72" color="grey">mdi-file-document-outline</v-icon>
            </v-sheet>
            <v-sheet
              v-else-if="isComicMedia"
              color="grey-darken-3"
              rounded="lg"
              class="d-flex align-center justify-center"
              min-height="240"
            >
              <v-img v-if="thumb" :src="thumb" max-height="480"/>
              <v-icon v-else size="72" color="grey">mdi-book-open-page-variant-outline</v-icon>
            </v-sheet>
            <EditDialogMediaPanel
              v-else-if="isVideoMedia"
              mode="media"
              is-video-media
              :media="media"
              :is-file-exists="isFileExists"
              :image-src="thumb ?? undefined"
              :image-path="imgPath ?? undefined"
              :cropper-options="cropperOps"
              :min-width="500"
              @edited="onImageEdited"
              @update-big-preview="onBigPreviewChange"
            />
            <EditDialogMediaPanel
              v-else
              mode="media"
              :image-src="thumb ?? undefined"
              :image-path="imgPath ?? undefined"
              :cropper-options="cropperOps"
              :min-width="500"
              @edited="onImageEdited"
            />
            <div class="edit-dialog-media-actions">
              <EditDialogHistoryAction entity-type="media" :entity-id="Number(media?.id)" placement="media" :disabled="formDirty" @restored="requestClose" />
              <EditDialogQuickAction icon="mdi-file-cog-outline" :label="t('originals.title')" placement="media" @click="mediaFiles?.open()" />
            </div>
          </template>
        </EditPinnedMetaValues>
    <template #dialogs>
      <div v-if="navList.length > 1" class="media-nav media-nav--prev">
        <v-btn
          icon="mdi-chevron-left"
          size="large"
          variant="flat"
          color="surface"
          :disabled="!hasPrev || navigating"
          :title="`${t('common.previous')} (Alt+←)`"
          :aria-label="t('common.previous')"
          @click="goTo(-1)"
        />
      </div>
      <div v-if="navList.length > 1" class="media-nav media-nav--next">
        <v-btn
          icon="mdi-chevron-right"
          size="large"
          variant="flat"
          color="surface"
          :disabled="!hasNext || navigating"
          :title="`${t('common.next')} (Alt+→)`"
          :aria-label="t('common.next')"
          @click="goTo(1)"
        />
      </div>
    </template>
  </EditDialogShell>
</template>

<script setup lang="ts">
import {ref, computed, nextTick, onMounted, onBeforeUnmount, watch} from 'vue'
import type {MediaItem} from '@/types/stores'
import type {MediaType} from '@/types/media'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {useDialogsStore} from '@/stores/dialogs'
import {useItemsStore} from '@/stores/items'
import {useContextMenu} from '@/stores/contextMenu'
import {isAdultUiAvailable} from '@/services/adultFeatures'
import {setNotification} from '@/services/notificationService'
import {useAutoSceneScrapeBatch} from '@mediachips/plugin-adult/composables/useAutoSceneScrapeBatch'
import {useEventBus} from '@/utils/eventBus'
import {parseMediaFilePath} from '@shared/mediaPath'
import {isTmdbUiAvailable} from '@/services/tmdbFeatures'
import {typedApi} from '@/services/typedApi'
import {loadImageDisplayUrl} from '@/utils/imageSource'
import {buildLocalFileUrl, checkFileExists as checkPathExists} from '@/services/fileService'
import {resolveMediaThumbDisplayUrl} from '@/utils/thumbSource'
import {invalidateVideoThumbCaches} from '@/utils/thumbDisplayCache'
import EditPinnedMetaValues from "@/components/items/EditPinnedMetaValues.vue"
import MediaFiles from '@/components/items/MediaFiles.vue'
import MediaMarks from '@/components/items/MediaMarks.vue'
import EditDialogMediaPanel from "@/components/items/EditDialogMediaPanel.vue"
import EditDialogShell from '@/components/dialogs/editing/EditDialogShell.vue'
import EditDialogHistoryAction from '@/components/dialogs/editing/EditDialogHistoryAction.vue'
import EditDialogQuickAction from '@/components/dialogs/editing/EditDialogQuickAction.vue'
import {useEditDialogGuard, type EditDialogHeaderButton} from '@/composable/useEditDialog'
import {useItemsListSync} from '@/composable/itemsListSync'
import path from 'path-browserify'
import {
  getCurrentMediaType,
  getMediaDeleteAssetFolder,
  isAudioMediaType,
  isImageMediaType,
  isTextMediaType,
  isComicMediaType,
  isVideoMediaType,
} from '@/utils/mediaType'

const mediaFiles = ref<InstanceType<typeof MediaFiles>>()

interface EditComponentInstance {
  save?: () => Promise<boolean>
  isDirty?: () => boolean
  syncMediaFile?: (patch: Partial<MediaItem>) => void
}

const props = defineProps<{
  dialog?: boolean
  media?: MediaItem | null
  mediaType?: MediaType | null
}>()

const listSync = useItemsListSync()
const appStore = useAppStore()
const dialogsStore = useDialogsStore()
const itemsStore = useItemsStore()
const contextMenuStore = useContextMenu()
const eventBus = useEventBus()
const {runForMedia: runSceneScrapeForMedia} = useAutoSceneScrapeBatch()
const {t} = useI18n()
const thumb = ref<string | null>(null)
const imgPath = ref<string | null>(null)
const isFileExists = ref(true)
const bigPreviewOpen = ref(false)
const buttons = ref<EditDialogHeaderButton[]>([])
const mediaPanelHidden = ref(false)
const editingComponent = ref<EditComponentInstance | null>(null)
const {formDirty, unsavedConfirm, forceClose, requestClose, onVisibilityChange: onDialogVisibilityChange} = useEditDialogGuard({
  setOpen: (show) => { dialogsStore.mediaEditing.show = show },
  editingComponent,
})
const cropperOps = ref({
  aspectRatio: 16 / 9,
})

const media = computed(() => props.media ?? dialogsStore.mediaEditing.media)

// Big preview teleports above the dialog; keep the dialog from treating
// those clicks as "outside" (which unmounts the preview and kills the menu).
const keepDialogOpen = computed(() => bigPreviewOpen.value || contextMenuStore.show)

function onBigPreviewChange(value: boolean) {
  bigPreviewOpen.value = value
}

const fileName = computed(() => {
  const filePath = media.value?.path || ''
  // Remote cards are stored by ID-based addresses; the last segment would be an ID.
  if (/^(gdrive|nas|onedrive|dropbox):\/\//.test(filePath)) return media.value?.name || media.value?.basename || ''
  return filePath.split('/').pop() || ''
})

const currentMediaType = computed(() =>
  getCurrentMediaType(
    appStore.mediaTypes,
    media.value?.mediaTypeId || itemsStore.environment?.media_type_id
  )
)

const isAudioMedia = computed(() => isAudioMediaType(currentMediaType.value))
const isImageMedia = computed(() => isImageMediaType(currentMediaType.value))
const isTextMedia = computed(() => isTextMediaType(currentMediaType.value))
const isComicMedia = computed(() => isComicMediaType(currentMediaType.value))
const isVideoMedia = computed(() => isVideoMediaType(currentMediaType.value))

const navList = computed(() => itemsStore.itemsOnPage)
const navIndex = computed(() => {
  const id = media.value?.id
  return id == null ? -1 : navList.value.findIndex(item => item.id === id)
})
const hasPrev = computed(() => navIndex.value > 0)
const hasNext = computed(() => navIndex.value >= 0 && navIndex.value < navList.value.length - 1)
const navigating = ref(false)

/** Flip to the neighbouring card of the current list; unsaved edits are saved first. */
async function goTo(offset: -1 | 1) {
  if (navigating.value || saving.value) return
  const target = navList.value[navIndex.value + offset]
  if (!target) return
  navigating.value = true
  try {
    if (formDirty.value) {
      const saved = await editingComponent.value?.save?.()
      if (!saved) return
      const savedId = media.value?.id
      if (savedId != null) listSync.getItemsFromDb({ids: [savedId], type: 'media'})
    }
    dialogsStore.editMedia(itemsStore.getItemById(target.id) ?? target)
  } finally {
    navigating.value = false
  }
}

function onNavKey(event: KeyboardEvent) {
  if (!dialogsStore.mediaEditing.show || !event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return
  if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return
  event.preventDefault()
  void goTo(event.key === 'ArrowLeft' ? -1 : 1)
}

function initButtons() {
  buttons.value = [{
    icon: "delete",
    text: t('common.delete'),
    color: "error",
    outlined: false,
    action: deleteMedia,
  }]

  if (isAdultUiAvailable() && isVideoMedia.value) {
    buttons.value.push({
      icon: 'search-web',
      text: t('actions.scrape_scene'),
      title: t('scene_scraper.title'),
      color: 'info',
      outlined: false,
      group: 'tpdb',
      action: openSceneScraper,
    })
    buttons.value.push({
      icon: 'cloud-download',
      text: t('actions.scrape_scene_auto'),
      title: t('context_menu.auto_scrape_scene'),
      color: 'info',
      outlined: false,
      group: 'tpdb',
      action: autoScrapeScene,
    })
  }

  if (isTmdbUiAvailable() && isVideoMedia.value) {
    buttons.value.push({
      icon: 'movie-search-outline',
      text: t('actions.tmdb_scrape'),
      color: 'primary',
      outlined: true,
      action: openTmdbScraper,
    })
  }

  buttons.value.push({
    icon: "content-save",
    text: t('common.save'),
    color: "success",
    outlined: false,
    shortcut: 'mod+s',
    action: save,
  })
}

function openSceneScraper() {
  if (!media.value) return
  dialogsStore.sceneScraper.media = {...media.value}
  dialogsStore.sceneScraper.show = true
}

function patchEditingMedia(mediaId: number, patch: Partial<MediaItem>) {
  const editing = dialogsStore.mediaEditing.media
  if (!editing || Number(editing.id) !== Number(mediaId)) return
  dialogsStore.mediaEditing.media = {...editing, ...patch}
}

/** The explicit "Auto" half of the TPDB button: applies the match without asking. */
async function autoScrapeScene() {
  const mediaId = media.value?.id
  if (mediaId == null || saving.value || dialogsStore.process.show) return

  // The form reloads from the library afterwards, so unsaved edits are saved first.
  if (formDirty.value) {
    saving.value = true
    const saved = await editingComponent.value?.save?.().finally(() => { saving.value = false })
    if (!saved) return
  }

  dialogsStore.process.show = true
  dialogsStore.process.text = t('scraper.auto_scrape_in_progress', {name: fileName.value})
  try {
    // The dialog's copy may be older than what was just saved, and the apply writes these fields back.
    const {data} = await typedApi.getMediaBasics({ids: [mediaId]})
    const fresh = data.items?.[0]
    if (!fresh) throw new Error(`Media ${mediaId} not found`)

    patchEditingMedia(mediaId, fresh as Partial<MediaItem>)

    const result = await runSceneScrapeForMedia({...media.value, ...fresh} as MediaItem)
    if (!result.success) return

    patchEditingMedia(mediaId, {
      name: result.mediaName || undefined,
      bookmark: result.mediaBookmark ?? undefined,
      ...(result.renamedPath
        ? {path: result.renamedPath, basename: parseMediaFilePath(result.renamedPath).basename}
        : {}),
    })
    await nextTick()
    eventBus.emit('transferSceneScrapedInfo')
  } catch (error) {
    console.error('Automatic scene scrape failed:', error)
    setNotification({
      type: 'error',
      title: t('scene_scraper.auto_scrape_failed'),
      text: t('scene_scraper.auto_scrape_error.api_error'),
    })
  } finally {
    dialogsStore.process.show = false
    dialogsStore.process.text = null
  }
}

function openTmdbScraper() {
  if (!media.value) return
  dialogsStore.tmdbScraper.media = {...media.value}
  dialogsStore.tmdbScraper.show = true
}

async function getImage() {
  const currentMedia = media.value
  if (!currentMedia?.id) return

  const mediaType = getCurrentMediaType(
    appStore.mediaTypes,
    currentMedia.mediaTypeId || itemsStore.environment?.media_type_id
  )

  if (isImageMediaType(mediaType)) {
    // Crop/save still writes the library thumb; the edit panel shows the original file.
    imgPath.value = path.join(appStore.mediaPath, 'images/thumbs', `${currentMedia.id}.jpg`)
    if (currentMedia.path) {
      thumb.value = await loadImageDisplayUrl(currentMedia, appStore.mediaPath, {
        preferFull: true,
        cacheBust: true,
      })
    } else {
      thumb.value = await loadImageDisplayUrl(currentMedia, appStore.mediaPath, {cacheBust: true})
    }

    const width = Number(currentMedia.width) || 1
    const height = Number(currentMedia.height) || 1
    cropperOps.value = {aspectRatio: width / height}
    return
  }

  if (isAudioMediaType(mediaType) || isTextMediaType(mediaType)) {
    imgPath.value = null
    thumb.value = null
    return
  }

  const mediaTypeFolder = getMediaDeleteAssetFolder(mediaType) || 'videos'
  imgPath.value = path.join(appStore.mediaPath, mediaTypeFolder, 'thumbs', `${currentMedia.id}.jpg`)

  if (isVideoMediaType(mediaType)) {
    invalidateVideoThumbCaches(currentMedia.id)
    const bust = itemsStore.thumbRefreshKeys[Number(currentMedia.id)] || Date.now()
    thumb.value = buildLocalFileUrl(imgPath.value, false, bust)
    cropperOps.value = {aspectRatio: 16 / 9}
    return
  }

  const thumbUrl = resolveMediaThumbDisplayUrl(appStore.mediaPath, mediaTypeFolder, currentMedia.id)
  thumb.value = thumbUrl
  cropperOps.value = {aspectRatio: 16 / 9}
}

async function onImageEdited() {
  await getImage()
  const mediaId = media.value?.id
  if (mediaId != null) {
    itemsStore.refreshThumb(mediaId, {regenerate: true})
  }
  listSync.getItemsFromDb({
    ids: [mediaId],
    type: 'media'
  })
}

const saving = ref(false)

async function save() {
  if (!editingComponent.value?.save) {
    console.error('Component or method not available')
    return
  }

  saving.value = true
  const saved = await editingComponent.value.save().finally(() => { saving.value = false })
  if (!saved) return

  const mediaId = media.value?.id
  if (mediaId != null) {
    listSync.getItemsFromDb({
      ids: [mediaId],
      type: 'media',
    })
    // Image metadata save does not change the library thumb; avoid a needless regenerate.
    if (!isImageMedia.value) {
      itemsStore.refreshThumb(mediaId, {regenerate: true})
    }
  }

  // Tags catalog + wall-card tags/values are already synced inside editingComponent.save().
  forceClose()
}

function deleteMedia() {
  const currentMedia = media.value
  if (!currentMedia || !dialogsStore?.confirm) return

  dialogsStore.confirm.checkBox = false
  dialogsStore.confirm.checkBox2 = false
  dialogsStore.confirm.checkBox2RequiresPrimary = true
  dialogsStore.confirm.checkBoxText = t('actions.delete_permanently')
  dialogsStore.confirm.checkBox2Text = t('actions.also_delete_files')
  dialogsStore.confirm.text = t('media.move_to_trash_confirm')
  dialogsStore.confirm.permanentText = t('media.delete_permanently_confirm')
  dialogsStore.confirm.warnOriginalDeletion = true
  dialogsStore.confirm.show = true
  dialogsStore.confirm.action = async () => {
    const permanent = Boolean(dialogsStore.confirm.checkBox)
    const withFile = Boolean(dialogsStore.confirm.checkBox2)
    await typedApi.deleteMediaOne({
      type: getMediaDeleteAssetFolder(currentMediaType.value),
      id: currentMedia.id,
      permanent,
      with_file: withFile,
      path: currentMedia.path,
    })

    listSync.removeEntitiesFromState({
      detail: {
        ids: [currentMedia.id],
        type: 'media',
      }
    })

    forceClose()
  }
}

onMounted(() => {
  window.addEventListener('keydown', onNavKey)
  initButtons()
  void getImage()
})

onBeforeUnmount(() => window.removeEventListener('keydown', onNavKey))

watch(() => media.value?.id, (mediaId, previousId) => {
  if (mediaId == null || mediaId === previousId) return
  bigPreviewOpen.value = false
  formDirty.value = false
  void getImage()
})

watch(() => dialogsStore.mediaEditing.show, (show) => {
  if (!show) {
    bigPreviewOpen.value = false
    formDirty.value = false
  }
})

watch(
  () => itemsStore.thumbRefreshKeys[Number(media.value?.id)],
  (version) => {
    if (version == null) return
    void getImage()
  },
)

watch(
  () => media.value?.path ?? null,
  (filePath) => {
    if (!filePath) {
      isFileExists.value = false
      return
    }

    void checkPathExists(filePath).then((exists) => {
      if (media.value?.path === filePath) {
        isFileExists.value = exists
      }
    })
  },
  {immediate: true},
)
</script>

<style scoped>
/* Sit just outside the dialog card; the overlay content is the positioning context. */
.media-nav {
  position: absolute;
  top: 50%;
  transform: translateY(-50%);
  z-index: 1;
}
.media-nav--prev { right: 100%; margin-right: 8px; }
.media-nav--next { left: 100%; margin-left: 8px; }
@media (max-width: 1100px) {
  .media-nav { display: none; }
}
</style>
