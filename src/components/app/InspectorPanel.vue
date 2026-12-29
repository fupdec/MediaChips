<template>
  <v-navigation-drawer
    app
    clipped
    permanent
    disable-resize-watcher
    location="right"
    :model-value="!collapsed"
    :width="panelWidth"
    class="inspector-panel inspector-panel--edit"
    :class="{
      'inspector-panel--empty': !focusedItem && !pendingDraft,
    }"
  >
    <div class="inspector-panel__inner">
      <div class="inspector-panel__header">
        <span class="inspector-panel__title">{{ t('browser_layout.inspector') }}</span>

        <div class="inspector-panel__header-actions">
          <!-- The drawer stays mounted while collapsed and the app bar then hosts its own bell;
               both menus share notificationsStore.show, so only one instance may exist at a time. -->
          <Notifications v-if="!collapsed" class="inspector-panel__notifications"/>

          <v-btn
            class="inspector-panel__toggle"
            icon
            variant="text"
            size="x-small"
            :aria-label="t('browser_layout.collapse_inspector')"
            @click="toggleInspector"
          >
            <v-tooltip activator="parent" location="top">
              <span class="d-inline-flex align-center ga-2">
                <span>{{ t('browser_layout.collapse_inspector') }}</span>
                <v-hotkey keys="i" variant="flat"/>
              </span>
            </v-tooltip>
            <!-- Same glyph as the app bar button that brings the panel back (and the sidebar's dock-left). -->
            <v-icon>mdi-dock-right</v-icon>
          </v-btn>

        </div>
      </div>

      <div
        v-if="pendingDraft && !focusedItem"
        class="inspector-panel__pending"
      >
        <v-icon
          size="40"
          class="mb-3"
          color="success"
        >
          mdi-file-plus-outline
        </v-icon>
        <div class="inspector-panel__name text-center">
          {{ pendingDraft.name }}
        </div>
        <div class="inspector-panel__path text-medium-emphasis text-center mt-1">
          {{ formatDisplayPath(pendingDraft.path) }}
        </div>
        <div
          v-if="pendingDraft.size != null"
          class="text-caption text-medium-emphasis mt-1"
        >
          {{ pendingSizeLabel }}
        </div>
        <v-chip
          class="mt-3"
          size="small"
          color="success"
          variant="tonal"
          label
        >
          {{ t('media.adding.browser_addable') }}
        </v-chip>
        <div class="d-flex flex-column ga-2 mt-4" style="width: 100%">
          <v-btn
            color="success"
            variant="flat"
            rounded="lg"
            prepend-icon="mdi-plus"
            @click="eventBus.emit('folders:pending-add', pendingDraft.path)"
          >
            {{ t('folders_browser.add_to_library') }}
          </v-btn>
          <v-btn
            variant="tonal"
            rounded="lg"
            prepend-icon="mdi-pencil-outline"
            @click="eventBus.emit('folders:pending-edit', pendingDraft.path)"
          >
            {{ t('common.editing') }}
          </v-btn>
        </div>
      </div>

      <InspectorBulkEditor
        v-else-if="isMultiSelect && supportsBulkEdit"
        ref="bulkRef"
        @open-full="openBulkEdit"
      />

      <div
        v-else-if="isMultiSelect"
        class="inspector-panel__multi"
      >
        <InspectorSelectionPreview />
      </div>

      <div
        v-else-if="!focusedItem"
        class="inspector-panel__empty"
      >
        <v-icon
          size="40"
          class="mb-3 opacity-40"
        >
          mdi-image-outline
        </v-icon>
        <div class="text-body-2 text-medium-emphasis text-center">
          {{ t('browser_layout.inspector_empty') }}
        </div>
        <div class="text-caption text-medium-emphasis text-center mt-2">
          {{ inspectorHint }}
        </div>
      </div>

      <template v-else>
        <div class="inspector-panel__scroll">
          <div
            class="inspector-panel__preview"
            :class="{'inspector-panel__preview--clickable': Boolean(previewSrc)}"
            :style="previewFrameStyle"
            @click="openPreviewViewer"
          >
            <InspectorCardPreview
              :key="previewSrc || 'missing'"
              :src="previewSrc"
              :kind="previewKind"
              :fit="previewFit"
              :path="mediaPath"
              :initials="tagInitials"
              :media-kind="mediaPlaceholderKind"
              @load="onThumbLoad"
              @error="onThumbError"
            />

            <!-- Overlay: crop always OK; recreate-from-video needs the source file.
                 Tag cards edit the main picture the same way the tag editor does. -->
            <div
              v-if="isVideoInspectorItem || canEditTagImage"
              class="inspector-panel__thumb-overlay"
              @click.stop
            >
              <div class="inspector-panel__thumb-overlay-actions">
                <template v-if="isVideoInspectorItem">
                  <DialogImageEditing
                    v-if="previewSrc"
                    detached
                    compact
                    variant="flat"
                    size="x-small"
                    :icon-size="16"
                    :image="previewSrc"
                    :options="{aspectRatio: 16 / 9}"
                    :image-path="videoThumbPath"
                    :min-width="500"
                    :min-height="281"
                    @edited="onThumbEdited"
                  />
                  <v-btn
                    :aria-label="t('image.create_thumb_source_missing')"
                    v-if="!isFileExists"
                    size="x-small"
                    variant="flat"
                    color="error"
                    rounded="lg"
                    icon
                    class="inspector-panel__thumb-overlay-missing"
                    v-tooltip:top="t('image.create_thumb_source_missing')"
                    tabindex="-1"
                    @click.stop
                  >
                    <v-icon size="16">mdi-file-alert</v-icon>
                  </v-btn>
                  <template v-else>
                    <v-btn
                      :aria-label="t('image.create_thumb_random')"
                      size="x-small"
                      variant="flat"
                      color="primary"
                      rounded="lg"
                      icon
                      v-tooltip:top="t('image.create_thumb_random')"
                      :loading="isCreatingThumb === 'random'"
                      :disabled="!canCreateThumb || isCreatingThumb != null"
                      @click="createVideoThumb('random')"
                    >
                      <v-icon size="16">mdi-dice-5-outline</v-icon>
                    </v-btn>
                    <v-btn
                      :aria-label="t('image.create_thumb_default')"
                      size="x-small"
                      variant="flat"
                      color="primary"
                      rounded="lg"
                      icon
                      v-tooltip:top="t('image.create_thumb_default')"
                      :loading="isCreatingThumb === 'default'"
                      :disabled="!canCreateThumb || isCreatingThumb != null"
                      @click="createVideoThumb('default')"
                    >
                      <v-icon size="16">mdi-restore</v-icon>
                    </v-btn>
                  </template>
                </template>
                <DialogImageEditing
                  v-else-if="canEditTagImage"
                  detached
                  compact
                  variant="flat"
                  size="x-small"
                  :icon-size="16"
                  :image="previewSrc || ''"
                  :suggest-query="tagSuggestQuery"
                  :options="tagCropperOptions"
                  :image-path="tagMainImagePath"
                  :tag-slot="tagImageSlot"
                  :min-width="tagImageMinWidth"
                  :min-height="tagImageMinHeight"
                  @edited="onTagImageEdited"
                />
              </div>
            </div>
          </div>

          <div
            v-if="isTag && galleryImages.length > 1"
            class="inspector-panel__gallery"
          >
            <button
              v-for="image in galleryImages"
              :key="image.type"
              type="button"
              class="inspector-panel__gallery-thumb"
              :class="{'inspector-panel__gallery-thumb--active': activeGalleryType === image.type}"
              :title="image.type"
              @click="activeGalleryType = image.type"
            >
              <img
                :src="image.src"
                alt=""
              >
              <span>{{ image.type }}</span>
            </button>
          </div>

          <div class="inspector-panel__identity">
            <div
              class="inspector-panel__name"
              :title="focusedItem.name"
            >
              {{ focusedItem.name || t('browser_layout.untitled') }}
            </div>

            <div
              v-if="mediaPath"
              class="inspector-panel__path"
              :title="formatDisplayPath(mediaPath, focusedMedia?.pathSourceName)"
            >
              <v-icon size="13" class="inspector-panel__path-icon">mdi-folder-outline</v-icon>
              <span class="inspector-panel__path-text">{{ formatDisplayPath(mediaPath, focusedMedia?.pathSourceName) }}</span>
            </div>

            <MediaOriginalsButton
              v-if="focusedMedia"
              class="inspector-panel__originals"
              :media="focusedMedia"
            />

            <MediaCatalogSourceInfo
              v-if="focusedMedia"
              class="inspector-panel__source"
              :media="focusedMedia"
            />
          </div>

          <details
            v-if="inspectorFacts.length"
            class="inspector-panel__details"
          >
            <summary class="inspector-panel__details-title">
              <v-icon size="15" class="inspector-panel__details-icon">mdi-information-outline</v-icon>
              <span class="inspector-panel__details-text">
                {{ isTag ? t('editing.tag_information') : t('editing.media_file_information') }}
              </span>
              <span class="inspector-panel__details-line" aria-hidden="true" />
              <v-icon size="16" class="inspector-panel__details-chevron">mdi-chevron-down</v-icon>
            </summary>
            <div class="inspector-panel__facts">
              <div
                v-for="fact in inspectorFacts"
                :key="fact.key"
                class="inspector-panel__fact"
              >
                <span class="inspector-panel__fact-label">{{ fact.label }}</span>
                <span class="inspector-panel__fact-value">{{ fact.value }}</span>
              </div>
            </div>
          </details>

          <div class="inspector-panel__body">

            <EditPinnedMetaValues
              v-if="focusedMedia"
              ref="editingRef"
              class="inspector-panel__editor"
              layout="inspector"
              :show-overview="false"
              :media="focusedMedia"
              @dirty-change="formDirty = $event"
              @saved="onSaved"
            />
            <EditPinnedMetaValues
              v-else-if="focusedTag && meta"
              ref="editingRef"
              class="inspector-panel__editor"
              layout="inspector"
              :show-overview="false"
              :tag="focusedTag"
              :meta="meta"
              @dirty-change="formDirty = $event"
              @saved="onSaved"
            />
          </div>
        </div>

        <div class="inspector-panel__actions">
          <v-btn
            color="primary"
            variant="flat"
            size="small"
            class="inspector-panel__action-btn inspector-panel__save-btn"
            prepend-icon="mdi-content-save"
            :loading="saving"
            :disabled="!formDirty || saving"
            @click="saveEdits"
          >
            {{ t('common.save') }}
          </v-btn>
          <v-btn
            color="primary"
            variant="tonal"
            size="small"
            class="inspector-panel__action-btn"
            prepend-icon="mdi-pencil-outline"
            :disabled="saving"
            @click="openFullEdit"
          >
            {{ t('browser_layout.open_full_editor') }}
          </v-btn>
        </div>
      </template>
    </div>
  </v-navigation-drawer>

  <DialogUnsaved
    :model-value="askUnsaved"
    @update:model-value="!$event && keepEditing()"
    @discard="discardEdits"
  />
</template>

<script setup lang="ts">
import {formatDisplayPath} from '@/utils/displayPath'
import {loadNotifications} from '@/components/app/appBarChunks'
import {getApiErrorMessage} from '@/types/vue'
import {computed, defineAsyncComponent, onUnmounted, ref, watch} from 'vue'
import path from 'path-browserify'
import {useI18n} from 'vue-i18n'
import EditPinnedMetaValues from '@/components/items/EditPinnedMetaValues.vue'
import DialogUnsaved from '@/components/dialogs/DialogUnsaved.vue'
import InspectorBulkEditor from '@/components/app/InspectorBulkEditor.vue'
import InspectorSelectionPreview from '@/components/app/InspectorSelectionPreview.vue'
import InspectorCardPreview, {
  type InspectorCardPreviewKind,
} from '@/components/app/InspectorCardPreview.vue'
import MediaOriginalsButton from '@/components/items/MediaOriginalsButton.vue'
import MediaCatalogSourceInfo from '@/components/items/MediaCatalogSourceInfo.vue'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {useDialogsStore} from '@/stores/dialogs'
import {useEventBus} from '@/utils/eventBus'
import {useItemsListSync} from '@/composable/itemsListSync'
import {checkFileExists, buildLocalFileUrl} from '@/services/fileService'
import {typedApi} from '@/services/typedApi'
import {getReadableFileSize} from '@/services/formatUtils'
import {
  isAudioMediaType,
  isImageMediaType,
  isTextMediaType,
  isComicMediaType,
  isVideoMediaType,
} from '@/utils/mediaType'
import {
  resolveMediaThumbDisplayUrl,
  resolveTagThumbDisplayUrl,
  isThumbUnavailable,
} from '@/utils/thumbSource'
import {invalidateVideoThumbCaches} from '@/utils/thumbDisplayCache'
import {refreshTagThumbDisplay} from '@/utils/tagThumbRefresh'
import {invalidateTagHoverCache} from '@/services/tagHoverCache'
import {invalidateTagPhotosCache} from '@/composable/tagPhotoSlideshow'
import {buildSuggestionQuery} from '@/utils/tagImageSuggestions'
import {TAG_IMAGE_SAVE_WIDTH} from '@shared/tagImages'
import type {ImageEditedPayload} from '@/components/dialogs/DialogImageEditing.vue'
import {useFoldersBrowserFocus} from '@/composable/useFoldersBrowserFocus'
import {useInspectorAutoOpen, useInspectorVisibility} from '@/composable/useInspectorVisibility'
import {useInspectorItemGuard} from '@/composable/useInspectorItemGuard'
import {setNotification} from '@/services/notificationService'
import type {MediaItem, Tag} from '@/types/stores'
import {buildMediaFacts, buildTagAssignmentFacts, type ItemFact} from '@/utils/itemFacts'
import {getTagInitials} from '@/utils/tagInitials'
import {
  inspectorStickerAspect,
  inspectorStickerThumbFit,
  inspectorTagAspectRatio,
} from '@/utils/inspectorStickerAspect'

const props = withDefaults(defineProps<{
  width?: number
}>(), {
  width: undefined,
})

const TAG_GALLERY_TYPES = ['main'] as const
type TagGalleryType = typeof TAG_GALLERY_TYPES[number]

type InspectorFact = ItemFact

type EditComponentInstance = {
  save?: (options?: {itemId?: number}) => Promise<boolean>
  discard?: () => void
  isDirty?: () => boolean
  hasUnsavedEdits?: () => boolean
  tryApplyAutoColorFromImage?: (color: string) => void
}

const {t} = useI18n()
const appStore = useAppStore()
const itemsStore = useItemsStore()
const dialogsStore = useDialogsStore()
const eventBus = useEventBus()
const listSync = useItemsListSync()
const {focused: foldersFocus} = useFoldersBrowserFocus()

const Notifications = defineAsyncComponent(loadNotifications)

const DialogImageEditing = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogImageEditing.vue').then((mod) => mod.default),
)

const {inspectorOpen, toggleInspector} = useInspectorVisibility()
useInspectorAutoOpen()
const collapsed = computed(() => !inspectorOpen.value)
const panelWidth = computed(() => props.width ?? 360)
const inspectorHint = computed(() => t('browser_layout.inspector_hint_edit'))

/** Horizontal space (px) the inspector occupies on the right edge, used by
  * floating elements (e.g. quick-action button) to avoid overlapping it. */
const inspectorRightEdge = computed(() =>
  collapsed.value ? 0 : panelWidth.value,
)

watch(inspectorRightEdge, (px) => {
  document.documentElement.style.setProperty('--app-inspector-width', `${px}px`)
}, {immediate: true})

onUnmounted(() => {
  document.documentElement.style.removeProperty('--app-inspector-width')
})

const thumbFailed = ref(false)
const detectedWidth = ref(0)
const detectedHeight = ref(0)
const galleryImages = ref<Array<{type: TagGalleryType; src: string}>>([])
const activeGalleryType = ref<TagGalleryType | null>(null)
const galleryLoadToken = ref(0)
const editingRef = ref<EditComponentInstance | null>(null)
const bulkRef = ref<InstanceType<typeof InspectorBulkEditor> | null>(null)
const formDirty = ref(false)
const saving = ref(false)
const tagAssignmentCounts = ref<{media: number; tags: number} | null>(null)
const tagAssignmentLoadToken = ref(0)

/** Lags behind the selection while unsaved edits wait for the user's answer. */
const {shown: shownTarget, askOpen: askUnsaved, keepEditing, discard: discardEdits} = useInspectorItemGuard({
  hasUnsavedEdits: () => bulkRef.value?.hasUnsavedEdits() || editingRef.value?.hasUnsavedEdits?.() || false,
  discardEdits: () => {
    bulkRef.value?.discard()
    editingRef.value?.discard?.()
  },
  saving: () => saving.value || Boolean(bulkRef.value?.isSaving()),
})

/** Several cards selected: show the bulk editor (or the pile) instead of the first item's metadata. */
const isMultiSelect = computed(() => shownTarget.value.multi)

const supportsBulkEdit = computed(() =>
  itemsStore.type === 'media' || itemsStore.type === 'tag',
)

function openBulkEdit(): void {
  if (!supportsBulkEdit.value || itemsStore.selection.length === 0) return
  dialogsStore.bulkEditingItems = true
  itemsStore.isSelect = false
}

type FocusedItem = (typeof itemsStore.entities)[number] | null

const focusedItem = computed((previous?: FocusedItem): FocusedItem => {
  const {id} = shownTarget.value
  if (id == null) return null
  // Cards are rendered from itemsOnPage; use that same live object first so
  // inline card changes (rating/favorite) are reflected immediately here.
  return itemsStore.itemsOnPage.find((item) => item.id === id)
    ?? itemsStore.entities.find((item) => item.id === id)
    // A filter or page change can take the edited item out of the list; its form stays until the edits are settled.
    ?? (previous?.id === id && editingRef.value?.hasUnsavedEdits?.() ? previous : null)
})

const pendingDraft = computed(() => (
  foldersFocus.value?.kind === 'pending' ? foldersFocus.value : null
))

const pendingSizeLabel = computed(() => {
  const size = pendingDraft.value?.size
  if (size == null) return ''
  return getReadableFileSize(size)
})

const isTag = computed(() => itemsStore.type === 'tag')

const focusedTag = computed(() =>
  isTag.value && focusedItem.value ? focusedItem.value as Tag : null,
)

const focusedMedia = computed(() =>
  !isTag.value && focusedItem.value ? focusedItem.value as MediaItem : null,
)

const meta = computed(() =>
  itemsStore.type === 'tag' ? itemsStore.meta : null,
)

const mediaType = computed(() => {
  if (!focusedMedia.value) return null
  return appStore.mediaTypes.find((item) => item.id === focusedMedia.value?.mediaTypeId) ?? null
})

const mediaPath = computed(() => String(focusedMedia.value?.path || ''))

const isVideoInspectorItem = computed(() =>
  !isTag.value &&
  focusedMedia.value != null &&
  isVideoMediaType(mediaType.value ?? undefined),
)

const canEditTagImage = computed(() =>
  Boolean(isTag.value && focusedTag.value?.id && meta.value?.id && appStore.dbPath),
)

const tagSuggestQuery = computed(() =>
  buildSuggestionQuery(focusedTag.value?.name, focusedTag.value?.synonyms),
)

const tagImageAspect = computed(() => inspectorTagAspectRatio(meta.value))

const tagImageMinWidth = TAG_IMAGE_SAVE_WIDTH

const tagImageMinHeight = computed(() =>
  Math.max(1, Math.floor(tagImageMinWidth / tagImageAspect.value)),
)

const tagCropperOptions = computed(() => ({
  aspectRatio: tagImageAspect.value,
  viewMode: 1,
  autoCropArea: 1,
  movable: true,
  rotatable: true,
  scalable: true,
  zoomable: true,
  cropBoxMovable: true,
  cropBoxResizable: true,
}))

const tagMainImagePath = computed(() => {
  const tag = focusedTag.value
  const category = meta.value
  if (!tag?.id || category?.id == null || !appStore.dbPath) return ''
  return path.join(appStore.dbPath, 'meta', String(category.id), `${tag.id}_main.jpg`)
})

const tagImageSlot = computed(() => {
  const tagId = Number(focusedTag.value?.id)
  if (!Number.isFinite(tagId) || tagId <= 0) return null
  return {tagId, slot: 'main' as const}
})

const isCreatingThumb = ref<'random' | 'default' | null>(null)
const isFileExists = ref(true)

const canCreateThumb = computed(() =>
  Boolean(isFileExists.value && focusedMedia.value?.id != null && focusedMedia.value?.path),
)

watch(
  mediaPath,
  (filePath) => {
    if (!filePath) {
      isFileExists.value = false
      return
    }
    void checkFileExists(filePath).then((exists) => {
      if (mediaPath.value === filePath) {
        isFileExists.value = exists
      }
    })
  },
  {immediate: true},
)

async function createVideoThumb(mode: 'random' | 'default') {
  const media = focusedMedia.value
  if (!media?.id || !media.path || !isFileExists.value || isCreatingThumb.value) return

  isCreatingThumb.value = mode
  try {
    await typedApi.taskCreateThumbForVideo({
      path: media.path,
      id: media.id,
      seekRatio: mode === 'random' ? Math.random() : 0.5,
    })
    invalidateVideoThumbCaches(media.id)
    thumbFailed.value = false
    itemsStore.refreshThumb(media.id)
  } catch (e) {
    console.error(e)
    setNotification({
      title: t('player.video_thumb_not_updated'),
      text: getApiErrorMessage(e),
      icon: 'image',
      type: 'error',
    })
  } finally {
    isCreatingThumb.value = null
  }
}

function onThumbEdited() {
  if (!focusedMedia.value) return
  invalidateVideoThumbCaches(focusedMedia.value.id)
  thumbFailed.value = false
  itemsStore.refreshThumb(focusedMedia.value.id)
}

async function onTagImageEdited(payload?: ImageEditedPayload) {
  const tag = focusedTag.value
  const category = meta.value
  if (!tag?.id || category?.id == null) return

  refreshTagThumbDisplay(itemsStore, appStore.dbPath, category.id, tag.id)
  invalidateTagPhotosCache(tag.id)
  invalidateTagHoverCache(category.id, tag.id)
  thumbFailed.value = false
  await loadTagGallery(tag, {cacheBust: true})

  if (payload?.extractedColor) {
    editingRef.value?.tryApplyAutoColorFromImage?.(payload.extractedColor)
  }

  listSync.getItemsFromDb({
    ids: [tag.id],
    type: 'tag',
  })

  void typedApi.enrollTagFaces({
    tagId: Number(tag.id),
    force: true,
  }).catch(() => undefined)
}

const mediaWidth = computed(() => {
  if (!focusedItem.value) return 0
  const fromItem = Number((focusedItem.value as MediaItem).width)
  if (Number.isFinite(fromItem) && fromItem > 0) return fromItem
  return detectedWidth.value
})

const mediaHeight = computed(() => {
  if (!focusedItem.value) return 0
  const fromItem = Number((focusedItem.value as MediaItem).height)
  if (Number.isFinite(fromItem) && fromItem > 0) return fromItem
  return detectedHeight.value
})

const mediaFacts = computed((): InspectorFact[] => {
  const media = focusedMedia.value
  if (!media) return []
  return buildMediaFacts(media, {
    t,
    mediaType: mediaType.value,
    fallbackWidth: detectedWidth.value,
    fallbackHeight: detectedHeight.value,
    // Views stay editable in the form — don't duplicate them in edit-mode facts.
    includeViews: false,
  })
})

const tagFacts = computed((): InspectorFact[] => {
  if (!isTag.value || !focusedTag.value) return []
  return buildTagAssignmentFacts(tagAssignmentCounts.value, t)
})

const inspectorFacts = computed((): InspectorFact[] => (
  isTag.value ? tagFacts.value : mediaFacts.value
))

const tagInitials = computed(() => getTagInitials(focusedItem.value?.name))

const mediaPlaceholderKind = computed(() => {
  if (isTag.value || !focusedMedia.value) return null
  if (isImageMediaType(mediaType.value ?? undefined)) return 'image' as const
  if (isAudioMediaType(mediaType.value ?? undefined)) return 'audio' as const
  if (isComicMediaType(mediaType.value ?? undefined)) return 'comic' as const
  if (isTextMediaType(mediaType.value ?? undefined)) return null
  return 'video' as const
})

const previewKind = computed((): InspectorCardPreviewKind => {
  if (isTag.value) return 'tag'
  return mediaPlaceholderKind.value ?? 'text'
})

const previewMedia = computed(() => ({
  width: mediaWidth.value,
  height: mediaHeight.value,
}))

const previewFit = computed(() => inspectorStickerThumbFit({
  itemType: isTag.value ? 'tag' : 'media',
  view: Number(itemsStore.view),
  mediaType: mediaType.value,
  media: previewMedia.value,
}))

const previewAspect = computed(() => inspectorStickerAspect({
  itemType: isTag.value ? 'tag' : 'media',
  view: Number(itemsStore.view),
  tagAspectRatio: inspectorTagAspectRatio(meta.value),
  mediaType: mediaType.value,
  media: previewMedia.value,
}))

/** Keep the card aspect when a tall preview would otherwise fill the panel. */
const previewFrameStyle = computed(() => ({
  aspectRatio: String(previewAspect.value),
  width: `min(100%, calc(min(36vh, 280px) * ${previewAspect.value}))`,
}))

const mediaThumbSrc = computed(() => {
  if (!focusedMedia.value || thumbFailed.value) return null
  if (!appStore.mediaPath) return null

  const id = focusedMedia.value.id
  // Reactive dependency: recompute when a thumbnail is regenerated/edited.
  const bust = itemsStore.thumbRefreshKeys[Number(id)] ?? 0

  let folder = 'videos'
  if (isImageMediaType(mediaType.value ?? undefined)) folder = 'images'
  else if (isAudioMediaType(mediaType.value ?? undefined)) folder = 'audio'
  else if (isTextMediaType(mediaType.value ?? undefined)) folder = 'text'
  else if (isComicMediaType(mediaType.value ?? undefined)) folder = 'comics'
  else if (!isVideoMediaType(mediaType.value ?? undefined)) folder = 'videos'

  if (isVideoMediaType(mediaType.value ?? undefined)) {
    return buildLocalFileUrl(
      path.join(appStore.mediaPath, folder, 'thumbs', `${id}.jpg`),
      false,
      bust,
    )
  }

  const url = resolveMediaThumbDisplayUrl(appStore.mediaPath, folder, id)
  return url && !isThumbUnavailable(url) ? url : null
})

/** Absolute path to the video's thumbnail file, used by the image editor. */
const videoThumbPath = computed(() => {
  const media = focusedMedia.value
  if (!media?.id || !appStore.mediaPath) return ''
  return path.join(appStore.mediaPath, 'videos', 'thumbs', `${media.id}.jpg`)
})

const previewSrc = computed(() => {
  if (thumbFailed.value) return null

  if (isTag.value) {
    const active = galleryImages.value.find((image) => image.type === activeGalleryType.value)
    if (active?.src) return active.src
    return galleryImages.value[0]?.src ?? null
  }

  return mediaThumbSrc.value
})

async function loadTagGallery(tag: Tag, {cacheBust = false}: {cacheBust?: boolean} = {}): Promise<void> {
  const token = ++galleryLoadToken.value
  galleryImages.value = []
  activeGalleryType.value = null

  const metaId = tag.metaId ?? meta.value?.id
  const dbPath = appStore.dbPath
  if (metaId == null || !dbPath) return

  const loaded: Array<{type: TagGalleryType; src: string}> = []
  for (const type of TAG_GALLERY_TYPES) {
    const filePath = path.join(dbPath, 'meta', String(metaId), `${tag.id}_${type}.jpg`)
    if (!(await checkFileExists(filePath))) continue
    if (token !== galleryLoadToken.value) return

    const src = resolveTagThumbDisplayUrl({
      dbPath,
      metaId,
      tagId: tag.id,
      type,
      cacheBust,
    })
    if (!isThumbUnavailable(src)) {
      loaded.push({type, src})
    }
  }

  if (token !== galleryLoadToken.value) return
  galleryImages.value = loaded
  activeGalleryType.value = loaded[0]?.type ?? null
}

function onThumbLoad(event: Event) {
  thumbFailed.value = false
  const img = event.target as HTMLImageElement | null
  const naturalW = Number(img?.naturalWidth) || 0
  const naturalH = Number(img?.naturalHeight) || 0
  if (naturalW > 0 && naturalH > 0) {
    detectedWidth.value = naturalW
    detectedHeight.value = naturalH
  }
}

function onThumbError() {
  thumbFailed.value = true
  detectedWidth.value = 0
  detectedHeight.value = 0
}

async function loadTagAssignmentCounts(tag: Tag) {
  const tagId = Number(tag.id)
  if (!Number.isFinite(tagId) || tagId <= 0) {
    tagAssignmentCounts.value = null
    return
  }

  const token = ++tagAssignmentLoadToken.value
  tagAssignmentCounts.value = null
  try {
    const res = await typedApi.getTagAssignmentCounts(tagId)
    if (token !== tagAssignmentLoadToken.value) return
    tagAssignmentCounts.value = {
      media: Number(res.data.media) || 0,
      tags: Number(res.data.tags) || 0,
    }
  } catch (error) {
    if (token !== tagAssignmentLoadToken.value) return
    console.log(error)
    tagAssignmentCounts.value = null
  }
}

watch(focusedItem, (item, previous) => {
  // Do not autosave on card switch: saving the in-place form across items has
  // been corrupting fields. useInspectorItemGuard asks before edits are dropped.
  thumbFailed.value = false
  detectedWidth.value = 0
  detectedHeight.value = 0
  galleryImages.value = []
  activeGalleryType.value = null
  // A list refresh replaces the object of the same item, and its form keeps the edits.
  if (item?.id !== previous?.id) formDirty.value = false
  tagAssignmentCounts.value = null

  if (isTag.value && item) {
    void loadTagGallery(item as Tag)
    void loadTagAssignmentCounts(item as Tag)
  }
}, {immediate: true})

watch(
  () => focusedTag.value ? itemsStore.thumbRefreshKeys[Number(focusedTag.value.id)] : undefined,
  (version, previous) => {
    if (version == null || version === previous || !focusedTag.value) return
    thumbFailed.value = false
    void loadTagGallery(focusedTag.value, {cacheBust: true})
  },
)

watch(activeGalleryType, () => {
  thumbFailed.value = false
  detectedWidth.value = 0
  detectedHeight.value = 0
})

async function saveEdits(): Promise<void> {
  if (!editingRef.value?.save || saving.value) return
  saving.value = true
  try {
    await editingRef.value.save()
  } finally {
    saving.value = false
  }
}

async function openFullEdit(): Promise<void> {
  if (!focusedItem.value) return
  if (itemsStore.type === 'media') {
    dialogsStore.editMedia(focusedItem.value as MediaItem, mediaType.value ?? undefined)
  } else if (itemsStore.type === 'tag' && meta.value) {
    dialogsStore.editTag(focusedItem.value as Tag, meta.value)
  }
}

function openPreviewViewer(): void {
  if (!previewSrc.value || !focusedItem.value) return

  if (isTag.value) {
    const sources = (galleryImages.value.length
      ? galleryImages.value
      : [{type: 'main' as const, src: previewSrc.value}]
    ).map((image) => ({
      src: image.src,
      name: `${focusedItem.value?.name || t('browser_layout.untitled')} (${image.type})`,
      width: image.type === activeGalleryType.value ? mediaWidth.value || undefined : undefined,
      height: image.type === activeGalleryType.value ? mediaHeight.value || undefined : undefined,
    }))
    const index = Math.max(0, galleryImages.value.findIndex(
      (image) => image.type === activeGalleryType.value,
    ))
    eventBus.emit('viewImage', {sources, index})
    return
  }

  if (isImageMediaType(mediaType.value ?? undefined) && focusedMedia.value) {
    itemsStore.viewImage({
      image: focusedMedia.value,
      previewSrc: previewSrc.value,
    })
    return
  }

  eventBus.emit('viewImage', {
    sources: [{
      src: previewSrc.value,
      name: String(focusedItem.value.name || t('browser_layout.untitled')),
      width: mediaWidth.value || undefined,
      height: mediaHeight.value || undefined,
    }],
    index: 0,
  })
}

function onSaved(payload: {id: number; type: 'tag' | 'media'}): void {
  formDirty.value = false
  // Catalog is already reloaded in EditPinnedMetaValues.save(); refetch for
  // authoritative tags/values (including folder-inherited links).
  listSync.getItemsFromDb({
    ids: [payload.id],
    type: payload.type,
  })
}
</script>

<style scoped lang="scss">
.inspector-panel {
  border-left: 1px solid rgba(var(--v-theme-on-surface), 0.08) !important;
  /* Show and hide at once; the content area does not slide either (app-preloader.scss). */
  transition: none !important;
}

.inspector-panel__inner {
  display: flex;
  flex-direction: column;
  height: 100%;
  overflow: hidden;
}

.inspector-panel__header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 6px 8px 6px 12px;
  z-index: 2;
  background: rgb(var(--v-theme-surface));
  min-height: 44px;
  box-sizing: border-box;
  flex-shrink: 0;
}

.inspector-panel__title {
  font-size: 0.7rem;
  font-weight: 600;
  letter-spacing: 0.04em;
  text-transform: uppercase;
  opacity: 0.6;
  line-height: 1.2;
  min-width: 0;
}

.inspector-panel__header-actions {
  display: flex;
  align-items: center;
  gap: 2px;
  margin-left: auto;
  flex-shrink: 0;

  /* Same rounded squares as the app bar and sidebar header, one step smaller for the panel header. */
  .v-btn {
    width: 30px !important;
    height: 30px !important;
    min-width: 30px !important;
    border-radius: 8px !important;
    color: rgba(var(--v-theme-on-surface), 0.72);

    &:hover {
      color: rgb(var(--v-theme-on-surface));
    }

    .v-icon {
      font-size: 18px;
    }
  }
}

.inspector-panel__notifications {
  flex-shrink: 0;

  :deep(.notifications-bell .v-btn) {
    width: 30px !important;
    height: 30px !important;
    min-width: 30px !important;
    border-radius: 8px !important;
    color: rgba(var(--v-theme-on-surface), 0.72);

    &:hover {
      color: rgb(var(--v-theme-on-surface));
    }

    .v-icon {
      font-size: 18px;
    }
  }
}

.inspector-panel__toggle {
  flex-shrink: 0;
}

.inspector-panel__empty,
.inspector-panel__pending {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  flex: 1;
  padding: 24px 16px;
  min-height: 220px;
}

.inspector-panel__pending {
  justify-content: flex-start;
  padding-top: 32px;
}

.inspector-panel__preview {
  position: relative;
  width: 100%;
  max-width: 100%;
  max-height: min(36vh, 280px);
  flex-shrink: 0;
  margin-inline: auto;
  overflow: hidden;
  border-radius: 17px;
  background: #7878782b;

  &--clickable {
    cursor: zoom-in;
  }
}

.inspector-panel__thumb-overlay {
  position: absolute;
  bottom: 8px;
  right: 8px;
  display: flex;
  align-items: center;
  pointer-events: none;
}

.inspector-panel__thumb-overlay-actions {
  display: flex;
  align-items: center;
  gap: 4px;
  pointer-events: auto;

  :deep(.v-btn) {
    background: rgba(var(--v-theme-primary), 0.55) !important;
    backdrop-filter: blur(20px);
    border: 1px solid rgba(255, 255, 255, 0.1);
  }

  :deep(.v-btn:hover) {
    background: rgba(var(--v-theme-primary), 0.75) !important;
  }

  :deep(.inspector-panel__thumb-overlay-missing) {
    background: rgba(var(--v-theme-error), 0.55) !important;
    pointer-events: auto;
    cursor: default;
  }

  :deep(.inspector-panel__thumb-overlay-missing:hover) {
    background: rgba(var(--v-theme-error), 0.55) !important;
  }
}

.inspector-panel__details {
  margin-top: 0;
  // Air between the file facts and the editor toolbar / first section below.
  padding-bottom: 6px;

  &[open] {
    padding-bottom: 14px;
  }
}

.inspector-panel__details-title {
  display: flex;
  align-items: center;
  gap: 6px;
  min-height: 26px;
  padding: 4px 0 4px 8px;
  cursor: pointer;
  list-style: none;
  user-select: none;
  color: rgba(var(--v-theme-on-surface), 0.75);

  &:hover {
    color: rgb(var(--v-theme-on-surface));
  }
}

.inspector-panel__details-icon {
  opacity: 0.6;
}

.inspector-panel__details-text {
  font-size: 0.6875rem;
  font-weight: 600;
  letter-spacing: 0.05em;
  text-transform: uppercase;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.inspector-panel__details-line {
  flex: 1 1 auto;
  height: 1px;
  min-width: 12px;
  background: rgba(var(--v-border-color), var(--v-border-opacity));
}

.inspector-panel__details-chevron {
  opacity: 0.6;
  transition: transform 150ms ease;
}

.inspector-panel__details-title::-webkit-details-marker {
  display: none;
}

.inspector-panel__details[open] .inspector-panel__details-chevron {
  transform: rotate(180deg);
}

.inspector-panel__facts {
  display: flex;
  flex-direction: column;
  gap: 1px;
  padding: 2px 0 4px;
  font-size: 0.75rem;
  line-height: 1.35;
}

.inspector-panel__fact {
  display: grid;
  // Same label column as the property rows of the inline editor below.
  grid-template-columns: 88px minmax(0, 1fr);
  column-gap: 8px;
  align-items: baseline;
  min-width: 0;
  padding: 3px 8px;
  border-radius: 8px;

  &:hover {
    background: rgba(var(--v-theme-on-surface), 0.035);
  }
}



.inspector-panel__fact-label {
  color: rgba(var(--v-theme-on-surface), 0.6);
  font-weight: 500;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.inspector-panel__fact-value {
  min-width: 0;
  font-weight: 500;
  font-variant-numeric: tabular-nums;
  overflow-wrap: anywhere;
}

.inspector-panel__gallery {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 6px;
  padding: 8px 0 0;
}

.inspector-panel__gallery-thumb {
  display: flex;
  flex-direction: column;
  align-items: stretch;
  gap: 3px;
  padding: 0;
  border: 1px solid transparent;
  border-radius: 8px;
  background: transparent;
  color: inherit;
  cursor: pointer;
  overflow: hidden;

  img {
    width: 100%;
    aspect-ratio: 1;
    object-fit: cover;
    border-radius: 6px;
    display: block;
    background: rgba(var(--v-theme-on-surface), 0.04);
  }

  span {
    font-size: 0.62rem;
    text-align: center;
    text-transform: uppercase;
    letter-spacing: 0.03em;
    opacity: 0.55;
    line-height: 1.2;
  }

  &:hover {
    background: rgba(var(--v-theme-on-surface), 0.04);
  }

  &--active {
    border-color: rgba(var(--v-theme-primary), 0.55);

    span {
      opacity: 1;
      color: rgb(var(--v-theme-primary));
      font-weight: 600;
    }
  }
}

.inspector-panel__scroll {
  flex: 1 1 auto;
  min-height: 0;
  overflow: auto;
  padding: 8px 8px 12px;
}

.inspector-panel__body {
  padding: 0;
}

.inspector-panel__identity {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 4px;
  padding: 12px 8px 4px;
}

.inspector-panel__originals {
  margin-top: 4px;
}

.inspector-panel__source {
  width: 100%;
}

.inspector-panel__multi {
  display: flex;
  flex-direction: column;
  flex: 1 1 auto;
  min-height: 0;
}

.inspector-panel__actions {
  position: relative;
  z-index: 2;
  display: flex;
  flex-direction: row;
  gap: 8px;
  padding: 10px 12px 12px;
  background: rgb(var(--v-theme-surface));
  border-top: 1px solid rgba(var(--v-theme-on-surface), 0.06);
  box-shadow: 0 -8px 16px rgba(0, 0, 0, 0.12);
  flex-shrink: 0;
}

.inspector-panel__name {
  font-size: 1rem;
  font-weight: 600;
  line-height: 1.3;
  word-break: break-word;
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  line-clamp: 2;
  overflow: hidden;
}

.inspector-panel__path {
  display: flex;
  align-items: center;
  gap: 4px;
  max-width: 100%;
  font-size: 0.7rem;
  color: rgba(var(--v-theme-on-surface), 0.6);
}

.inspector-panel__path-icon {
  flex: 0 0 auto;
  opacity: 0.7;
}

.inspector-panel__path-text {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.inspector-panel__pending .inspector-panel__path {
  justify-content: center;
  white-space: normal;
  word-break: break-all;
}

.inspector-panel__color-swatch {
  width: 14px;
  height: 14px;
  border-radius: 50%;
  border: 1px solid rgba(var(--v-theme-on-surface), 0.16);
  flex-shrink: 0;
}

.inspector-panel__editor {
  min-width: 0;
}

.inspector-panel__action-btn {
  flex: 1 1 0;
  min-width: 0;
}

/* Vuetify tints a disabled flat button with its colour, which read as a pale "success" button. Show a neutral state instead. */
.inspector-panel__save-btn.v-btn--disabled {
  opacity: 1;
  background: rgba(var(--v-theme-on-surface), 0.08) !important;
  color: rgba(var(--v-theme-on-surface), 0.4) !important;
}
</style>
