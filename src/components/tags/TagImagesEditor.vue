<template>
  <div class="tag-images-editor">
    <div class="tag-images-editor__stage" :style="{aspectRatio: String(current?.aspectRatio || 1)}">
      <v-img
        v-if="current?.src"
        :src="current.src"
        cover
        position="top center"
        class="tag-images-editor__image"
        @click="openViewer(slotIndexInViewer)"
      />
      <div v-else class="tag-images-editor__empty">
        <v-icon size="44">mdi-image-plus-outline</v-icon>
        <div class="text-body-2">{{ t('tags.images_slot_empty') }}</div>
      </div>
      <v-chip v-if="current" class="tag-images-editor__badge" size="small" label>
        {{ slotLabel(current.type) }}
      </v-chip>
    </div>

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
        size="small"
        variant="text"
        color="error"
        prepend-icon="mdi-delete-outline"
        :disabled="busy"
        @click="slotToDelete = current"
      >
        {{ t('common.delete') }}
      </v-btn>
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
        }"
        :aria-selected="index === currentIndex"
        @click="emit('update:currentIndex', index)"
      >
        <span class="tag-images-editor__thumb" :style="{aspectRatio: item.type === 'header' ? '2.3' : '1'}">
          <v-img v-if="item.src" :src="item.src" cover position="top center" />
          <v-icon v-else size="20">mdi-plus</v-icon>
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
          variant="tonal"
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
        @dragenter.prevent="draggingFiles = true"
        @dragover.prevent
        @dragleave="draggingFiles = false"
        @drop.prevent="onFilesDrop"
      >
        <div v-if="loaded && !photos.length" class="tag-images-editor__photos-empty text-medium-emphasis text-body-2">
          {{ t('tags.photos_empty') }}
        </div>
        <div v-for="(photo, index) in photos" :key="photo.id" class="tag-images-editor__photo">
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
import {computed, defineAsyncComponent, onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import DialogConfirm from '@/components/dialogs/DialogConfirm.vue'
import DialogTagImageCrop from '@/components/tags/DialogTagImageCrop.vue'
import {invalidateTagPhotosCache} from '@/composable/tagPhotoSlideshow'
import {setNotification} from '@/services/notificationService'
import {typedApi} from '@/services/typedApi'
import {useEventBus} from '@/utils/eventBus'
import {resolveTagPhotoUrl} from '@/utils/thumbSource'
import {isTagImageSlot, type TagImageSlot, type TagImageSlotInfo} from '@shared/tagCover'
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

const photos = ref<TagPhoto[]>([])
const loaded = ref(false)
const busy = ref(false)
const uploading = ref(false)
const draggingFiles = ref(false)
const fileInput = ref<HTMLInputElement | null>(null)
const slotToDelete = ref<SlotImage | null>(null)
const coverPhoto = ref<TagPhoto | null>(null)
const slotInfos = ref<TagImageSlotInfo[]>([])
const cardAspectRatio = computed(() => props.images.find((image) => image.type === 'main')?.aspectRatio ?? 1)
let stamp = 0

const current = computed(() => props.images[props.currentIndex])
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
  setNotification({type: 'error', title: t('common.error'), text})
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
  setNotification({type: 'success', title: t('tags.photos_set_main_done')})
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
    setNotification({type: 'success', text: t('image.deleted')})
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

watch(() => props.tagId, () => {
  loaded.value = false
  void load()
})

onMounted(load)
</script>

<style scoped>
.tag-images-editor {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.tag-images-editor__stage {
  position: relative;
  width: 100%;
  max-height: 60vh;
  border-radius: 16px;
  overflow: hidden;
  background: rgba(var(--v-theme-on-surface), 0.06);
}

.tag-images-editor__image {
  width: 100%;
  height: 100%;
  cursor: zoom-in;
}

.tag-images-editor__empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  width: 100%;
  height: 100%;
  min-height: 160px;
  color: rgba(var(--v-theme-on-surface), 0.55);
}

.tag-images-editor__badge {
  position: absolute;
  left: 8px;
  top: 8px;
  opacity: 0.92;
}

.tag-images-editor__actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
}

.tag-images-editor__slots {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(64px, 1fr));
  gap: 8px;
}

.tag-images-editor__slot {
  display: flex;
  flex-direction: column;
  align-items: stretch;
  gap: 4px;
  padding: 4px;
  border: 2px solid transparent;
  border-radius: 12px;
  background: none;
  color: inherit;
  cursor: pointer;
}

.tag-images-editor__slot--active {
  border-color: rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), 0.08);
}

.tag-images-editor__thumb {
  display: flex;
  align-items: center;
  justify-content: center;
  border-radius: 8px;
  overflow: hidden;
  background: rgba(var(--v-theme-on-surface), 0.06);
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
  gap: 8px;
  margin-bottom: 8px;
}

.tag-images-editor__photo-row {
  display: flex;
  gap: 8px;
  overflow-x: auto;
  padding: 2px;
  border-radius: 12px;
  outline: 2px dashed transparent;
}

.tag-images-editor__photo-row--drop {
  outline-color: rgb(var(--v-theme-primary));
}

.tag-images-editor__photos-empty {
  padding: 8px 4px;
}

.tag-images-editor__photo {
  position: relative;
  flex: 0 0 84px;
  border-radius: 10px;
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
