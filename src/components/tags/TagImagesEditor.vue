<template>
  <div ref="editorElement" class="tag-images-editor" :class="{'tag-images-editor--dragging': dragActive}">
    <div
      class="tag-images-editor__stage"
      :class="{
        'tag-images-editor__stage--empty': !current?.src,
        'tag-images-editor__stage--drop': current && dropTarget === `stage:${current.type}`,
      }"
      :style="current?.src ? {aspectRatio: String(current?.aspectRatio || 1)} : undefined"
      @dragenter="current && onSlotDragOver($event, `stage:${current.type}`)"
      @dragover="current && onSlotDragOver($event, `stage:${current.type}`)"
      @dragleave="onSlotDragLeave"
      @drop="current && onSlotDrop($event, current.type)"
    >
      <v-img
        v-if="current?.src"
        :src="current.src"
        cover
        position="top center"
        class="tag-images-editor__image"
        @click="openViewer(slotIndexInViewer)"
      />
      <div v-else class="tag-images-editor__empty">
        <v-icon size="22">mdi-image-outline</v-icon>
        <span class="text-body-2">{{ t('tags.images_slot_none') }}</span>
      </div>
      <div v-if="current && dropTarget === `stage:${current.type}`" class="tag-images-editor__drop-hint">
        <v-icon size="22">mdi-crop</v-icon>
        <span class="text-body-2">{{ t('tags.images_slot_drop') }}</span>
      </div>
      <PhotoAttribution v-if="current?.src" :value="currentAttribution" class="tag-images-editor__credit" />
      <v-progress-linear v-if="slotUploading" indeterminate absolute location="bottom" color="primary" />
      <v-chip v-if="current?.src" class="tag-images-editor__badge" size="small" label variant="flat" color="surface">
        {{ slotLabel(current.type) }}
      </v-chip>
      <div v-if="current" class="tag-images-editor__actions">
        <DialogImageEditing
          detached
          compact
          :image="current.src || ''"
          :suggest-query="suggestQuery"
          :options="cropperOptions"
          :image-path="current.path"
          :tag-slot="isTagImageSlot(current.type) ? {tagId, slot: current.type} : null"
          :min-width="current.width"
          :min-height="current.height"
          @edited="emit('edited', $event)"
        />
        <v-btn
          v-if="current.type !== 'main' && !current.missing"
          icon="mdi-delete-outline"
          size="small"
          variant="tonal"
          color="error"
          rounded="lg"
          :disabled="busy"
          :title="t('common.delete')"
          :aria-label="t('common.delete')"
          @click="slotToDelete = current"
        />
      </div>
    </div>

    <div class="tag-images-editor__slots" role="tablist">
      <button
        v-for="(item, index) in images"
        :key="item.key || item.type"
        type="button"
        role="tab"
        class="tag-images-editor__slot"
        :class="{
          'tag-images-editor__slot--active': index === currentIndex,
          'tag-images-editor__slot--missing': item.missing,
          'tag-images-editor__slot--drop': dropTarget === `slot:${item.type}`,
        }"
        :aria-selected="index === currentIndex"
        @click="emit('update:currentIndex', index)"
        @dragenter="onSlotDragOver($event, `slot:${item.type}`)"
        @dragover="onSlotDragOver($event, `slot:${item.type}`)"
        @dragleave="onSlotDragLeave"
        @drop="onSlotDrop($event, item.type)"
      >
        <span class="tag-images-editor__thumb">
          <v-img v-if="item.src" :src="item.src" cover position="top center" />
          <v-icon v-else size="18">mdi-plus</v-icon>
        </span>
        <span class="tag-images-editor__slot-label">{{ slotLabel(item.type) }}</span>
      </button>
    </div>

    <div class="tag-images-editor__photos">
      <div class="tag-images-editor__photos-head">
        <span class="text-subtitle-2">{{ t('tags.photos_tab') }}</span>
        <span v-if="photos.length" class="text-caption text-medium-emphasis">{{ photos.length }}</span>
        <v-spacer />
        <v-btn
          size="small"
          variant="text"
          color="primary"
          prepend-icon="mdi-image-plus"
          :loading="uploading"
          @click="fileInput?.click()"
        >
          {{ t('tags.photos_add') }}
        </v-btn>
        <input ref="fileInput" type="file" accept="image/*" multiple hidden @change="onFilesPicked">
      </div>

      <div
        class="tag-images-editor__photo-row"
        :class="{'tag-images-editor__photo-row--drop': draggingFiles}"
        @dragenter.prevent="draggingFiles = hasFiles($event)"
        @dragover.prevent
        @dragleave="draggingFiles = false"
        @drop.prevent="onFilesDrop"
      >
        <div v-if="loaded && !photos.length" class="tag-images-editor__photos-empty">
          <v-icon icon="mdi-image-outline" size="18" aria-hidden="true" />
          <span>{{ t('tags.photos_drop_paste_hint', {shortcut: pasteShortcut}) }}</span>
        </div>
        <div
          v-for="(photo, index) in photos"
          :key="photo.id"
          class="tag-images-editor__photo"
          draggable="true"
          @dragstart="onPhotoDragStart($event, photo)"
          @dragend="endDrag"
        >
          <v-img
            :src="photoSrc(photo)"
            :aspect-ratio="3 / 4"
            cover
            class="tag-images-editor__photo-img"
            @click="openViewer(availableSlots.length + index)"
          />
          <v-icon v-if="photo.favorite" class="tag-images-editor__photo-heart" size="16" color="pink">mdi-heart</v-icon>
          <div class="tag-images-editor__photo-actions">
            <v-btn
              icon="mdi-image-check-outline"
              size="x-small"
              variant="flat"
              :title="t('tags.cover_use')"
              :aria-label="t('tags.cover_use')"
              :disabled="busy"
              @click.stop="coverPhoto = photo"
            />
            <v-btn
              icon="mdi-delete-outline"
              size="x-small"
              variant="flat"
              color="error"
              :title="t('tags.photos_delete')"
              :aria-label="t('tags.photos_delete')"
              @click.stop="removePhoto(photo)"
            />
          </div>
        </div>
      </div>
    </div>

    <DialogTagImageCrop
      v-if="coverPhoto"
      :tag-id="tagId"
      :photo="coverPhoto"
      :card-aspect-ratio="cardAspectRatio"
      :initial-slot="current && isTagImageSlot(current.type) ? current.type : 'main'"
      :slots="slotInfos"
      @close="coverPhoto = null"
      @saved="onCoverSaved"
    />

    <DialogConfirm
      v-if="slotToDelete"
      variant="delete"
      :dialog="Boolean(slotToDelete)"
      @delete="deleteSlot"
      @close="slotToDelete = null"
    >
      <div class="font-weight-medium mb-1">
        {{ t('tags.photos_delete_slot_title', {name: slotLabel(slotToDelete.type)}) }}
      </div>
      <div class="text-medium-emphasis">{{ t('tags.photos_delete_slot_text') }}</div>
    </DialogConfirm>
  </div>
</template>

<script setup lang="ts">
import PhotoAttribution from './PhotoAttribution.vue'
import {takePastedImages} from '@/utils/pastedImages'
import {computed, defineAsyncComponent, onBeforeUnmount, onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import DialogConfirm from '@/components/dialogs/DialogConfirm.vue'
import DialogTagImageCrop from '@/components/tags/DialogTagImageCrop.vue'
import {invalidateTagPhotosCache} from '@/composable/tagPhotoSlideshow'
import {setNotification} from '@/services/notificationService'
import {typedApi} from '@/services/typedApi'
import {useEventBus} from '@/utils/eventBus'
import {resolveTagPhotoUrl} from '@/utils/thumbSource'
import {isTagImageSlot, TAG_CROP_CENTER, type TagImageSlot, type TagImageSlotInfo} from '@shared/tagCover'
import {tagPhotoLabel, type TagPhoto} from '@shared/tagPhotos'
import type {ImageEditedPayload} from '@/components/dialogs/DialogImageEditing.vue'

const DialogImageEditing = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogImageEditing.vue'),
)

interface SlotImage {
  type: string
  path: string
  src: string
  aspectRatio: number
  width: number
  height: number
  key: string
  missing?: boolean
}

const props = defineProps<{
  tagId: number
  /** Image slots of the tag (main, avatar, header), including empty ones. */
  images: SlotImage[]
  currentIndex: number
  suggestQuery?: string
}>()

const emit = defineEmits<{
  edited: [payload?: ImageEditedPayload]
  'update:currentIndex': [index: number]
}>()

const {t} = useI18n()
const appStore = useAppStore()
const eventBus = useEventBus()

const editorElement = ref<HTMLElement | null>(null)
const pasteShortcut = /mac/i.test(navigator.platform || '') ? '⌘V' : 'Ctrl+V'
let pasteTarget: HTMLElement | null = null
const onPaste = async (event: ClipboardEvent) => {
  const images = takePastedImages(event)
  if (images.length) await addFiles(images)
}
const photos = ref<TagPhoto[]>([])
const loaded = ref(false)
const busy = ref(false)
const uploading = ref(false)
const draggingFiles = ref(false)
/** `stage:<slot>` or `slot:<slot>` while a photo is dragged over it. */
const dropTarget = ref<string | null>(null)
const slotUploading = ref(false)
/** Something that can go to a slot is being dragged: every slot shows it accepts drops. */
const dragActive = ref(false)
const fileInput = ref<HTMLInputElement | null>(null)
const slotToDelete = ref<SlotImage | null>(null)
const coverPhoto = ref<TagPhoto | null>(null)
const slotInfos = ref<TagImageSlotInfo[]>([])
const cardAspectRatio = computed(() => props.images.find((image) => image.type === 'main')?.aspectRatio ?? 1)
let stamp = 0

const current = computed(() => props.images[props.currentIndex])
const currentAttribution = computed(() => {
  const photoId = slotInfos.value.find((slot) => slot.slot === current.value?.type)?.photoId
  return photos.value.find((photo) => photo.id === photoId)?.attribution ?? null
})
const availableSlots = computed(() => props.images.filter((image) => image.src && !image.missing))
const slotIndexInViewer = computed(() =>
  Math.max(0, availableSlots.value.findIndex((image) => image === current.value)))

const cropperOptions = computed(() => ({
  aspectRatio: current.value?.aspectRatio || 1,
  viewMode: 1,
  autoCropArea: 1,
  movable: true,
  rotatable: true,
  scalable: true,
  zoomable: true,
  cropBoxMovable: true,
  cropBoxResizable: true,
}))

const SLOT_LABEL_KEYS: Record<string, string> = {
  main: 'tags.photos_slot_main',
  avatar: 'tags.photos_slot_avatar',
  header: 'tags.photos_slot_header',
}
const slotLabel = (type: string) => SLOT_LABEL_KEYS[type] ? t(SLOT_LABEL_KEYS[type]) : type
const photoSrc = (photo: TagPhoto) => resolveTagPhotoUrl(appStore.dbPath, photo.id, stamp || false)

function notifyError(error: unknown, fallback: string) {
  const data = (error as {response?: {data?: {message?: string; code?: string}}})?.response?.data
  const text = data?.code === 'duplicate' ? t('tags.photos_duplicate') : data?.message || fallback
  setNotification({context: [props.suggestQuery || `#${props.tagId}`], type: 'error', title: t('common.error'), text})
}

function openViewer(index: number) {
  const sources = [
    ...availableSlots.value.map((image) => ({src: image.src, name: slotLabel(image.type)})),
    ...photos.value.map((photo) => ({src: photoSrc(photo), name: tagPhotoLabel(photo) || t('tags.photos_tab')})),
  ]
  if (!sources.length) return
  eventBus.emit('viewImage', {sources, index})
}

async function load() {
  if (!props.tagId) return
  try {
    const res = await typedApi.listTagPhotos(props.tagId)
    photos.value = res.data.photos ?? []
    slotInfos.value = (await typedApi.listTagImageSlots(props.tagId)).data.slots ?? []
  } catch (error) {
    notifyError(error, t('tags.photos_load_failed'))
  } finally {
    loaded.value = true
  }
}

/** The main image, avatar or header was made from a photo; the parent reloads the files. */
async function onCoverSaved(slot: TagImageSlot) {
  slotInfos.value = (await typedApi.listTagImageSlots(props.tagId)).data.slots ?? []
  setNotification({context: [props.suggestQuery || `#${props.tagId}`], type: 'success', title: t('tags.photos_cover_saved'), text: slotLabel(slot)})
  emit('edited')
  const index = props.images.findIndex((image) => image.type === slot)
  if (index >= 0) emit('update:currentIndex', index)
}

async function deleteSlot() {
  const target = slotToDelete.value
  slotToDelete.value = null
  if (!target || target.type === 'main') return
  busy.value = true
  try {
    if (isTagImageSlot(target.type)) await typedApi.clearTagImageSlot(props.tagId, target.type)
    setNotification({context: [props.suggestQuery || `#${props.tagId}`], type: 'success', title: t('image.deleted'), text: slotLabel(target.type)})
    emit('edited')
  } catch (error) {
    notifyError(error, t('image.delete_failed'))
  } finally {
    busy.value = false
  }
}

async function removePhoto(photo: TagPhoto) {
  try {
    await typedApi.deleteTagPhoto(props.tagId, photo.id)
    photos.value = photos.value.filter((item) => item.id !== photo.id)
    invalidateTagPhotosCache(props.tagId)
  } catch (error) {
    notifyError(error, t('tags.photos_delete_failed'))
  }
}

function readAsDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(String(reader.result ?? ''))
    reader.onerror = () => reject(reader.error ?? new Error('Could not read the file'))
    reader.readAsDataURL(file)
  })
}

async function addFiles(files: File[]) {
  const images = files.filter((file) => file.type.startsWith('image/'))
  if (!images.length || uploading.value) return
  uploading.value = true
  try {
    for (const file of images) {
      try {
        const res = await typedApi.addTagPhoto(props.tagId, {image: await readAsDataUrl(file), source: 'upload'})
        photos.value = [...photos.value, res.data.photo]
      } catch (error) {
        notifyError(error, t('tags.photos_add_failed'))
      }
    }
  } finally {
    uploading.value = false
    stamp = Date.now()
    invalidateTagPhotosCache(props.tagId)
  }
}

async function onFilesPicked(event: Event) {
  const input = event.target as HTMLInputElement
  const files = Array.from(input.files ?? [])
  input.value = ''
  await addFiles(files)
}

async function onFilesDrop(event: DragEvent) {
  draggingFiles.value = false
  await addFiles(Array.from(event.dataTransfer?.files ?? []))
}

/** A photo of the row being dragged onto the main image, avatar or header. */
const PHOTO_DRAG_TYPE = 'application/x-mediachips-tag-photo'

const hasFiles = (event: DragEvent) => Array.from(event.dataTransfer?.types ?? []).includes('Files')
const canDropOnSlot = (event: DragEvent) =>
  hasFiles(event) || Array.from(event.dataTransfer?.types ?? []).includes(PHOTO_DRAG_TYPE)

function onPhotoDragStart(event: DragEvent, photo: TagPhoto) {
  if (!event.dataTransfer) return
  event.dataTransfer.setData(PHOTO_DRAG_TYPE, String(photo.id))
  event.dataTransfer.effectAllowed = 'copy'
  dragActive.value = true
}

function endDrag() {
  dragActive.value = false
  dropTarget.value = null
}

/** Files dragged into the window from the system: show the targets as soon as they enter. */
function onWindowDragEnter(event: DragEvent) {
  if (hasFiles(event)) dragActive.value = true
}

/** The drag left the window: same test as the global media drop (relatedTarget is not reliable alone). */
function onWindowDragLeave(event: DragEvent) {
  const next = event.relatedTarget
  if (next instanceof Node && document.documentElement.contains(next)) return
  const {clientX, clientY} = event
  if (clientX <= 0 || clientY <= 0 || clientX >= window.innerWidth || clientY >= window.innerHeight) endDrag()
}

function onSlotDragOver(event: DragEvent, target: string) {
  if (!canDropOnSlot(event)) return
  event.preventDefault()
  if (event.dataTransfer) event.dataTransfer.dropEffect = 'copy'
  dropTarget.value = target
}

function onSlotDragLeave(event: DragEvent) {
  const element = event.currentTarget as HTMLElement | null
  if (element && event.relatedTarget instanceof Node && element.contains(event.relatedTarget)) return
  dropTarget.value = null
}

/**
 * A photo (file from the system or a photo of the row) dropped on a slot becomes that slot's
 * image at once, cut to the slot's shape around the centre of the picture.
 */
async function onSlotDrop(event: DragEvent, type: string) {
  if (!canDropOnSlot(event)) return
  event.preventDefault()
  event.stopPropagation()
  endDrag()
  if (!isTagImageSlot(type) || busy.value || slotUploading.value) return
  const photoId = Number(event.dataTransfer?.getData(PHOTO_DRAG_TYPE))
  const file = Array.from(event.dataTransfer?.files ?? []).find((item) => item.type.startsWith('image/'))
  if (!photoId && !file) return
  slotUploading.value = true
  try {
    if (photoId) {
      await typedApi.setTagImageSlot(props.tagId, type, {photoId, crop: TAG_CROP_CENTER})
    } else if (file) {
      const res = await typedApi.setTagImageSlot(props.tagId, type, {
        image: await readAsDataUrl(file),
        source: 'upload',
        crop: TAG_CROP_CENTER,
      })
      if (res.data.created) {
        stamp = Date.now()
        invalidateTagPhotosCache(props.tagId)
        photos.value = (await typedApi.listTagPhotos(props.tagId)).data.photos ?? []
      }
    }
    await onCoverSaved(type)
  } catch (error) {
    notifyError(error, t('tags.photos_set_main_failed'))
  } finally {
    slotUploading.value = false
  }
}

watch(() => props.tagId, () => {
  loaded.value = false
  void load()
})

/** A scraper (TPDB, TMDB, CamGirlFinder) added photos or slots: show them without reopening. */
function onScraperImages() {
  stamp = Date.now()
  invalidateTagPhotosCache(props.tagId)
  void load()
}

onMounted(() => {
  document.addEventListener('dragenter', onWindowDragEnter, true)
  document.addEventListener('dragleave', onWindowDragLeave, true)
  document.addEventListener('drop', endDrag, true)
  document.addEventListener('dragend', endDrag, true)
  // Listen within this edit dialog, so nested image editors keep their own paste handling.
  pasteTarget = editorElement.value?.closest<HTMLElement>('.edit-dialog-card') ?? editorElement.value
  pasteTarget?.addEventListener('paste', onPaste)
  void load()
  eventBus.on('scraperGotImages', onScraperImages)
})

onBeforeUnmount(() => {
  document.removeEventListener('dragenter', onWindowDragEnter, true)
  document.removeEventListener('dragleave', onWindowDragLeave, true)
  document.removeEventListener('drop', endDrag, true)
  document.removeEventListener('dragend', endDrag, true)
  pasteTarget?.removeEventListener('paste', onPaste)
  eventBus.off('scraperGotImages', onScraperImages)
})
</script>

<style scoped>
.tag-images-editor {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.tag-images-editor__stage {
  position: relative;
  width: 100%;
  max-height: 46vh;
  border-radius: 14px;
  overflow: hidden;
  background: rgba(var(--v-theme-on-surface), 0.06);
}

.tag-images-editor__stage--empty {
  display: flex;
  align-items: center;
  min-height: 116px;
  border: 1px dashed rgba(var(--v-theme-on-surface), 0.3);
  background: none;
}

/* While dragging, every place that accepts the photo is marked; the one under the pointer stronger. */
.tag-images-editor--dragging .tag-images-editor__stage {
  outline: 2px dashed rgba(var(--v-theme-primary), 0.55);
  outline-offset: -2px;
}

.tag-images-editor--dragging .tag-images-editor__stage--empty {
  border-color: transparent;
  background: rgba(var(--v-theme-primary), 0.06);
}

.tag-images-editor--dragging .tag-images-editor__slot {
  border-style: dashed;
  border-color: rgba(var(--v-theme-primary), 0.55);
  background: rgba(var(--v-theme-primary), 0.05);
}

.tag-images-editor__stage.tag-images-editor__stage--drop {
  outline: 2px dashed rgb(var(--v-theme-primary));
  outline-offset: -2px;
}

.tag-images-editor__drop-hint {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  background: rgba(var(--v-theme-primary), 0.16);
  color: rgb(var(--v-theme-primary));
  font-weight: 500;
  pointer-events: none;
}

.tag-images-editor__image {
  width: 100%;
  height: 100%;
  cursor: zoom-in;
}

.tag-images-editor__empty {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 6px 56px 6px 14px;
  color: rgba(var(--v-theme-on-surface), 0.6);
  white-space: nowrap;
}

.tag-images-editor__badge {
  position: absolute;
  left: 8px;
  top: 8px;
  font-weight: 500;
  box-shadow: 0 1px 6px rgb(0 0 0 / 28%);
}

.tag-images-editor__credit {
  position: absolute;
  left: 8px;
  bottom: 8px;
}

.tag-images-editor__actions {
  position: absolute;
  right: 6px;
  bottom: 6px;
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 3px;
  border-radius: 12px;
  background: rgb(var(--v-theme-surface));
  box-shadow: 0 1px 6px rgb(0 0 0 / 28%);
}

/* Same inset as the panel's collapse button in the opposite corner. */
.tag-images-editor__stage--empty .tag-images-editor__actions {
  right: 7px;
  bottom: 7px;
  padding: 0;
  background: none;
}

/* The buttons only show while the pointer is over the image area (always on touch screens). */
.tag-images-editor__actions {
  opacity: 0;
  transition: opacity 0.15s;
}

.tag-images-editor__stage:hover .tag-images-editor__actions,
.tag-images-editor__actions:focus-within {
  opacity: 1;
}

@media (hover: none) {
  .tag-images-editor__actions {
    opacity: 1;
  }
}

.tag-images-editor__slots {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 6px;
}

.tag-images-editor__slot {
  display: flex;
  flex-direction: column;
  align-items: stretch;
  gap: 3px;
  padding: 3px;
  border: 2px solid transparent;
  border-radius: 12px;
  background: none;
  color: inherit;
  cursor: pointer;
  transition: background-color 0.15s, border-color 0.15s;
}

.tag-images-editor__slot:hover {
  background: rgba(var(--v-theme-on-surface), 0.05);
}

.tag-images-editor__slot--active {
  border-color: rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), 0.08);
}

.tag-images-editor__slot.tag-images-editor__slot--drop {
  border-style: dashed;
  border-color: rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), 0.12);
}

.tag-images-editor__thumb {
  display: flex;
  align-items: center;
  justify-content: center;
  height: 52px;
  border-radius: 8px;
  overflow: hidden;
  background: rgba(var(--v-theme-on-surface), 0.06);
}

.tag-images-editor__thumb :deep(.v-img) {
  width: 100%;
  height: 100%;
}

.tag-images-editor__slot--missing .tag-images-editor__thumb {
  border: 1px dashed rgba(var(--v-theme-on-surface), 0.35);
  background: none;
}

.tag-images-editor__slot-label {
  font-size: 11px;
  line-height: 1.2;
  text-align: center;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tag-images-editor__photos-head {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-bottom: 4px;
}

.tag-images-editor__photo-row {
  display: flex;
  gap: 6px;
  overflow-x: auto;
  padding: 2px;
  border-radius: 12px;
  outline: 2px dashed transparent;
}

.tag-images-editor__photo-row--drop {
  outline-color: rgb(var(--v-theme-primary));
}

.tag-images-editor__photos-empty {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  min-width: 0;
  padding: 10px 12px;
  border: 1px dashed rgba(var(--v-theme-on-surface), 0.12);
  border-radius: 10px;
  background: rgba(var(--v-theme-on-surface), 0.025);
  color: rgba(var(--v-theme-on-surface), 0.5);
  font-size: 12px;
  line-height: 1.4;
}

.tag-images-editor__photos-empty .v-icon {
  flex-shrink: 0;
  opacity: 0.7;
}

.tag-images-editor__photo {
  position: relative;
  flex: 0 0 64px;
  border-radius: 8px;
  overflow: hidden;
}

.tag-images-editor__photo-img {
  cursor: zoom-in;
}

.tag-images-editor__photo-heart {
  position: absolute;
  left: 4px;
  bottom: 4px;
}

.tag-images-editor__photo-actions {
  position: absolute;
  top: 3px;
  right: 3px;
  display: flex;
  flex-direction: column;
  gap: 3px;
  opacity: 0;
  transition: opacity 0.15s;
}

.tag-images-editor__photo:hover .tag-images-editor__photo-actions,
.tag-images-editor__photo:focus-within .tag-images-editor__photo-actions {
  opacity: 1;
}
</style>
