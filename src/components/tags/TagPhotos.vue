<template>
  <div
    class="tag-photos"
    :class="{'tag-photos--dragging-files': draggingFiles}"
    @dragenter.prevent="onFilesDragEnter"
    @dragover.prevent
    @dragleave="onFilesDragLeave"
    @drop.prevent="onFilesDrop"
  >
    <div class="tag-photos__toolbar">
      <v-btn
        color="primary"
        variant="tonal"
        prepend-icon="mdi-image-plus"
        :loading="busy"
        @click="fileInput?.click()"
      >
        {{ t('tags.photos_add') }}
      </v-btn>
      <v-btn variant="text" prepend-icon="mdi-link-variant" :disabled="busy" @click="urlDialog = true">
        {{ t('tags.photos_add_url') }}
      </v-btn>
      <v-btn variant="text" prepend-icon="mdi-image-search-outline" :disabled="busy" @click="pickerOpen = true">
        {{ t('tags.photos_from_library') }}
      </v-btn>
      <v-btn variant="text" :disabled="busy" @click="openverseOpen = true">{{ t('openverse.title') }}</v-btn>
      <v-spacer />
      <TagEnrollmentQuality
        v-if="metaId && tagId"
        ref="qualityRef"
        :tag-id="tagId"
        :meta-id="metaId"
        @result="faceResult = $event"
      />
      <v-btn
        v-if="photos.length"
        :variant="selectMode ? 'flat' : 'text'"
        :color="selectMode ? 'primary' : undefined"
        prepend-icon="mdi-checkbox-multiple-marked-outline"
        @click="toggleSelectMode"
      >
        {{ selectMode ? t('tags.photos_select_done') : t('tags.photos_select') }}
      </v-btn>
      <v-btn
        :icon="cardSlideshow ? 'mdi-animation-play' : 'mdi-animation-outline'"
        variant="text"
        :color="cardSlideshow ? 'primary' : undefined"
        :title="t('tags.photos_card_slideshow')"
        :aria-label="t('tags.photos_card_slideshow')"
        :aria-pressed="cardSlideshow"
        @click="toggleCardSlideshow"
      />
      <v-btn
        v-if="hasFavorites"
        :variant="favoritesOnly ? 'flat' : 'text'"
        :color="favoritesOnly ? 'primary' : undefined"
        prepend-icon="mdi-heart"
        @click="favoritesOnly = !favoritesOnly"
      >
        {{ t('tags.photos_favorites_only') }}
      </v-btn>
      <v-btn
        v-if="hasFavorites && !favoritesAreFirst"
        variant="text"
        prepend-icon="mdi-sort-variant"
        :disabled="filtering"
        @click="applyOrder(favoritesFirst(photos))"
      >
        {{ t('tags.photos_favorites_first') }}
      </v-btn>
      <v-select
        v-if="years.length > 1"
        v-model="yearFilter"
        :items="years"
        :label="t('tags.photos_year')"
        clearable
        density="compact"
        variant="outlined"
        hide-details
        class="tag-photos__year"
      />
      <span v-if="progress" class="tag-photos__progress text-medium-emphasis">
        {{ t('tags.photos_upload_progress', {done: progress.done, total: progress.total}) }}
      </span>
      <input
        ref="fileInput"
        type="file"
        accept="image/*"
        multiple
        hidden
        @change="onFilesPicked"
      >
    </div>

    <div v-if="selectMode" class="tag-photos__bulk">
      <span class="text-medium-emphasis">{{ t('tags.photos_selected', {count: selectedIds.size}) }}</span>
      <v-btn variant="text" size="small" @click="selectAllVisible">{{ t('tags.photos_select_all') }}</v-btn>
      <v-btn variant="text" size="small" prepend-icon="mdi-heart" :disabled="!selectedIds.size" @click="bulkFavorite(true)">
        {{ t('tags.photos_bulk_favorite') }}
      </v-btn>
      <v-btn variant="text" size="small" prepend-icon="mdi-heart-outline" :disabled="!selectedIds.size" @click="bulkFavorite(false)">
        {{ t('tags.photos_bulk_unfavorite') }}
      </v-btn>
      <v-btn variant="text" size="small" color="error" prepend-icon="mdi-delete-outline" :disabled="!selectedIds.size" @click="bulkDeleteOpen = true">
        {{ t('common.delete') }}
      </v-btn>
    </div>

    <div v-if="loaded && !photos.length" class="tag-photos__empty text-medium-emphasis">
      <v-icon size="40">mdi-image-multiple-outline</v-icon>
      <div>{{ t('tags.photos_empty') }}</div>
    </div>

    <div v-else-if="filtering && !visiblePhotos.length" class="tag-photos__empty text-medium-emphasis">
      <div>{{ t('tags.photos_no_match') }}</div>
    </div>

    <div v-else class="tag-photos__grid">
      <div
        v-for="(photo, index) in visiblePhotos"
        :key="photo.id"
        class="tag-photos__item"
        :class="{
          'tag-photos__item--drop': dropIndex === index && dragIndex !== index,
          'tag-photos__item--selected': selectedIds.has(photo.id),
        }"
        :draggable="!filtering && !selectMode"
        @dragstart="onDragStart($event, index)"
        @dragover.prevent="onDragOver(index)"
        @drop.prevent.stop="onDrop(index)"
        @dragend="resetDrag"
      >
        <v-img
          :src="photoSrc(photo)"
          :aspect-ratio="3 / 4"
          cover
          class="tag-photos__image"
          @click="onPhotoClick(photo, index)"
        />
        <div v-if="slotsOf(photo).length" class="tag-photos__slots">
          <v-chip v-for="item in slotsOf(photo)" :key="item" size="x-small" label color="primary" variant="flat">
            {{ slotLabel(item) }}
          </v-chip>
        </div>
        <v-icon
          v-if="faceGrade(photo)"
          icon="mdi-face-recognition"
          size="18"
          :color="faceGradeColor(faceGrade(photo))"
          class="tag-photos__face"
          :title="t('tags.photos_face_reference', {grade: t(`enrollment_quality.grade_${faceGrade(photo)}`)})"
        />
        <PhotoAttribution
          :value="photo.attribution"
          class="tag-photos__credit"
          :class="{'tag-photos__credit--shifted': faceGrade(photo)}"
        />
        <v-icon
          v-if="selectMode"
          :icon="selectedIds.has(photo.id) ? 'mdi-check-circle' : 'mdi-circle-outline'"
          :color="selectedIds.has(photo.id) ? 'primary' : undefined"
          class="tag-photos__check"
          size="26"
        />
        <v-btn
          v-if="!selectMode"
          :icon="photo.favorite ? 'mdi-heart' : 'mdi-heart-outline'"
          size="x-small"
          variant="flat"
          :color="photo.favorite ? 'pink' : undefined"
          class="tag-photos__favorite"
          :class="{'tag-photos__favorite--on': photo.favorite}"
          :title="photo.favorite ? t('tags.photos_unfavorite') : t('tags.photos_favorite')"
          :aria-label="photo.favorite ? t('tags.photos_unfavorite') : t('tags.photos_favorite')"
          @click.stop="toggleFavorite(photo)"
        />
        <div v-if="photo.year || photo.caption" class="tag-photos__info" :title="photo.caption ?? ''">
          <span v-if="photo.year" class="tag-photos__year-badge">{{ photo.year }}</span>
          <span v-if="photo.caption" class="tag-photos__caption">{{ photo.caption }}</span>
        </div>
        <div v-if="!selectMode" class="tag-photos__actions">
          <v-btn
            icon="mdi-pencil-outline"
            size="x-small"
            variant="flat"
            :title="t('tags.photos_edit')"
            :aria-label="t('tags.photos_edit')"
            @click.stop="openEdit(photo)"
          />
          <v-btn
            v-if="index > 0 && !filtering"
            icon="mdi-arrow-collapse-left"
            size="x-small"
            variant="flat"
            :title="t('tags.photos_move_first')"
            :aria-label="t('tags.photos_move_first')"
            @click.stop="moveToStart(index)"
          />
          <v-btn
            icon="mdi-image-check-outline"
            size="x-small"
            variant="flat"
            :title="t('tags.cover_use')"
            :aria-label="t('tags.cover_use')"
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

    <DialogTagImageCrop
      v-if="coverPhoto"
      :tag-id="tagId"
      :photo="coverPhoto"
      :card-aspect-ratio="cardAspectRatio"
      :slots="slotInfos"
      @close="coverPhoto = null"
      @saved="onCoverSaved"
    />

 <DialogPickImages
      v-model="pickerOpen"
      :tag-id="tagId"
      :exclude="photos.flatMap((photo) => photo.sourceMediaId == null ? [] : [photo.sourceMediaId])"
      @picked="addFromLibrary"
    />

    <DialogOpenverse v-model="openverseOpen" :tag-id="tagId" :initial-query="tagName" @imported="load()" />
    <v-dialog v-model="editDialog" :fullscreen="smAndDown" scrollable width="480">
      <v-card rounded="xl">
        <DialogHeader
          icon="pencil-outline"
          :header="t('tags.photos_details_title')"
          :buttons="editButtons"
          closable
          @close="editDialog = false"
        />
        <v-card-text class="pa-4">
          <PhotoAttribution :value="editTarget?.attribution" inline />
          <v-text-field
            v-model="editCaption"
            :label="t('tags.photos_caption')"
            :counter="TAG_PHOTO_CAPTION_MAX"
            :maxlength="TAG_PHOTO_CAPTION_MAX"
            variant="outlined"
            density="comfortable"
            rounded="lg"
            class="mb-2"
            autofocus
            @keydown.enter="saveEdit"
          />
          <v-text-field
            v-model="editYear"
            :label="t('tags.photos_year')"
            type="number"
            :min="TAG_PHOTO_MIN_YEAR"
            :max="new Date().getFullYear()"
            variant="outlined"
            density="comfortable"
            rounded="lg"
            hide-details
            @keydown.enter="saveEdit"
          />
        </v-card-text>
      </v-card>
    </v-dialog>

    <DialogConfirm
      v-if="bulkDeleteOpen"
      variant="delete"
      :dialog="bulkDeleteOpen"
      @delete="bulkDelete"
      @close="bulkDeleteOpen = false"
    >
      <div class="font-weight-medium mb-1">
        {{ t('tags.photos_bulk_delete_title', {count: selectedIds.size}, selectedIds.size) }}
      </div>
      <div class="text-medium-emphasis">{{ t('tags.photos_delete_slot_text') }}</div>
    </DialogConfirm>

    <v-dialog v-model="urlDialog" :fullscreen="smAndDown" scrollable width="560">
      <v-card rounded="xl">
        <DialogHeader
          icon="link-variant"
          :header="t('tags.photos_add_url')"
          :buttons="urlButtons"
          closable
          @close="urlDialog = false"
        />
        <v-card-text class="pa-4">
          <v-text-field
            v-model="urlValue"
            :placeholder="t('tags.photos_url_label')"
            variant="outlined"
            density="comfortable"
            rounded="lg"
            autofocus
            hide-details
            @keydown.enter="addFromUrl"
          />
        </v-card-text>
      </v-card>
    </v-dialog>

  </div>
</template>

<script setup lang="ts">
import DialogOpenverse from './DialogOpenverse.vue'
import PhotoAttribution from './PhotoAttribution.vue'
import {computed, onBeforeUnmount, onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useDisplay} from 'vuetify'
import {useAppStore} from '@/stores/app'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import DialogConfirm from '@/components/dialogs/DialogConfirm.vue'
import {typedApi} from '@/services/typedApi'
import {setNotification} from '@/services/notificationService'
import {useEventBus} from '@/utils/eventBus'
import {resolveTagPhotoUrl} from '@/utils/thumbSource'
import {invalidateTagPhotosCache} from '@/composable/tagPhotoSlideshow'
import {getCardSlideshowPref, setCardSlideshowPref} from '@/utils/tagCardPrefs'
import TagEnrollmentQuality, {type QualityResult} from '@/components/tags/TagEnrollmentQuality.vue'
import DialogPickImages from '@/components/galleries/DialogPickImages.vue'
import DialogTagImageCrop from '@/components/tags/DialogTagImageCrop.vue'
import type {TagImageSlot, TagImageSlotInfo} from '@shared/tagCover'
import {
  favoritesFirst,
  normalizeTagPhotoYear,
  tagPhotoLabel,
  TAG_PHOTO_CAPTION_MAX,
  TAG_PHOTO_MIN_YEAR,
  type TagPhoto,
  type TagPhotoSource,
} from '@shared/tagPhotos'

const props = defineProps<{
  tagId: number
  tagName?: string
  /** The tag's category; enables the face-reference readout for performer tags. */
  metaId?: number
  /** Card shape of the category, for cutting the main image. */
  cardAspectRatio?: number | null
}>()

const emit = defineEmits<{
  /** Photo count changed (after load, add, delete). */
  count: [count: number]
  /** The main image, avatar or header was made from a photo. */
  'cover-changed': [slot: TagImageSlot]
}>()

const {t} = useI18n()
const appStore = useAppStore()
const {smAndDown} = useDisplay()
const eventBus = useEventBus()

const photos = ref<TagPhoto[]>([])
const openverseOpen = ref(false)
const loaded = ref(false)
const busy = ref(false)
const progress = ref<{done: number; total: number} | null>(null)
const fileInput = ref<HTMLInputElement | null>(null)
const urlDialog = ref(false)
const coverPhoto = ref<TagPhoto | null>(null)
const slotInfos = ref<TagImageSlotInfo[]>([])
const urlButtons = computed(() => [{
  icon: 'plus',
  text: t('common.add'),
  color: 'success',
  variant: 'flat',
  disabled: !urlValue.value.trim(),
  action: addFromUrl,
}])
const urlValue = ref('')
const draggingFiles = ref(false)
const dragIndex = ref<number | null>(null)
const dropIndex = ref<number | null>(null)
// Bumped when the photo list changes so a replaced file is not served from cache.
const cacheStamp = ref(0)
let fileDragDepth = 0

const slotLabel = (type: string) => t(`tags.photos_slot_${type}`)
/** Main image, avatar and header that are made from this photo. */
const slotsOf = (photo: TagPhoto): TagImageSlot[] =>
  slotInfos.value.filter((info) => info.photoId === photo.id).map((info) => info.slot)

async function loadSlots() {
  try {
    slotInfos.value = (await typedApi.listTagImageSlots(props.tagId)).data.slots ?? []
  } catch {
    slotInfos.value = []
  }
}

async function onCoverSaved(slot: TagImageSlot) {
  await loadSlots()
  emit('cover-changed', slot)
}
const photoSrc = (photo: TagPhoto) => resolveTagPhotoUrl(appStore.dbPath, photo.id, cacheStamp.value || false)
const pickerOpen = ref(false)
const qualityRef = ref<{reload?: () => Promise<void>} | null>(null)
const faceResult = ref<QualityResult | null>(null)
/** Face-reference grade of a photo, when it was among the analyzed ones (favorites first, at most twelve). */
const faceGrade = (photo: TagPhoto): string | null =>
  faceResult.value?.images.find((image) => image.type === `photo-${photo.id}`)?.grade ?? null
const faceGradeColor = (grade: string | null) =>
  grade === 'good' ? 'success' : grade === 'ok' ? 'primary' : grade === 'weak' ? 'warning' : 'error'

// The readout depends on which photos exist and which are favorites, so refresh it (debounced) after edits.
let qualityTimer: ReturnType<typeof setTimeout> | null = null
const qualitySignature = computed(() => photos.value.map((photo) => `${photo.id}${photo.favorite ? '*' : ''}`).join(','))
watch(qualitySignature, (_next, previous) => {
  if (previous === undefined || !props.metaId) return
  if (qualityTimer) clearTimeout(qualityTimer)
  qualityTimer = setTimeout(() => void qualityRef.value?.reload?.(), 2000)
})
onBeforeUnmount(() => {
  if (qualityTimer) clearTimeout(qualityTimer)
})
const cardSlideshow = ref(getCardSlideshowPref())
function toggleCardSlideshow() {
  cardSlideshow.value = !cardSlideshow.value
  setCardSlideshowPref(cardSlideshow.value)
}
const favoritesOnly = ref(false)
const yearFilter = ref<number | null>(null)
const hasFavorites = computed(() => photos.value.some((photo) => photo.favorite))
const years = computed(() =>
  [...new Set(photos.value.flatMap((photo) => photo.year == null ? [] : [photo.year]))].sort((a, b) => b - a))
const filtering = computed(() => (favoritesOnly.value && hasFavorites.value) || yearFilter.value != null)
const visiblePhotos = computed(() => {
  if (!filtering.value) return photos.value
  return photos.value.filter((photo) =>
    (!favoritesOnly.value || photo.favorite) && (yearFilter.value == null || photo.year === yearFilter.value))
})
const favoritesAreFirst = computed(() => {
  const list = photos.value
  return list.every((photo, index) => photo.id === favoritesFirst(list)[index]?.id)
})
const photoName = (photo: TagPhoto) => tagPhotoLabel(photo) || t('tags.photos_tab')
const entries = computed(() => [
  ...visiblePhotos.value.map((photo) => ({src: photoSrc(photo), name: photoName(photo)})),
])

const selectMode = ref(false)
const selectedIds = ref(new Set<number>())
const bulkDeleteOpen = ref(false)

function toggleSelectMode() {
  selectMode.value = !selectMode.value
  selectedIds.value = new Set()
}

function toggleSelected(id: number) {
  const next = new Set(selectedIds.value)
  if (next.has(id)) next.delete(id)
  else next.add(id)
  selectedIds.value = next
}

function selectAllVisible() {
  const all = visiblePhotos.value.map((photo) => photo.id)
  selectedIds.value = new Set(all.every((id) => selectedIds.value.has(id)) ? [] : all)
}

function onPhotoClick(photo: TagPhoto, index: number) {
  if (selectMode.value) toggleSelected(photo.id)
  else openLightbox(index)
}

async function bulkFavorite(favorite: boolean) {
  const targets = photos.value.filter((photo) => selectedIds.value.has(photo.id) && photo.favorite !== favorite)
  if (!targets.length) return
  const results = await Promise.allSettled(targets.map((photo) => typedApi.updateTagPhoto(props.tagId, photo.id, {favorite})))
  const updated = new Map<number, TagPhoto>()
  let failed = 0
  results.forEach((result) => {
    if (result.status === 'fulfilled') updated.set(result.value.data.photo.id, result.value.data.photo)
    else failed += 1
  })
  setPhotos(photos.value.map((photo) => updated.get(photo.id) ?? photo))
  if (failed) notifyError(null, t('tags.photos_update_failed'))
}

async function bulkDelete() {
  bulkDeleteOpen.value = false
  const ids = [...selectedIds.value]
  const results = await Promise.allSettled(ids.map((id) => typedApi.deleteTagPhoto(props.tagId, id)))
  const removed = new Set(ids.filter((_, index) => results[index].status === 'fulfilled'))
  setPhotos(photos.value.filter((photo) => !removed.has(photo.id)))
  selectedIds.value = new Set(ids.filter((id) => !removed.has(id)))
  if (removed.size < ids.length) notifyError(null, t('tags.photos_delete_failed'))
  if (!photos.value.length) selectMode.value = false
}

const editDialog = ref(false)
const editTarget = ref<TagPhoto | null>(null)
const editCaption = ref('')
const editYear = ref('')
const editButtons = computed(() => [{
  icon: 'check',
  text: t('common.save'),
  color: 'success',
  variant: 'flat',
  action: saveEdit,
}])

function notifyError(error: unknown, fallback: string) {
  const data = (error as {response?: {data?: {message?: string; code?: string}}})?.response?.data
  const text = data?.code === 'duplicate'
    ? t('tags.photos_duplicate')
    : data?.message ?? (error instanceof Error ? error.message : '')
  setNotification({context: [props.tagName || `#${props.tagId}`], type: 'error', title: t('common.error'), text: text || fallback})
}

function setPhotos(next: TagPhoto[]) {
  photos.value = next
  invalidateTagPhotosCache(props.tagId)
  emit('count', next.length)
}

async function load() {
  if (!props.tagId) return
  try {
    const res = await typedApi.listTagPhotos(props.tagId)
    setPhotos(res.data.photos ?? [])
    await loadSlots()
  } catch (error) {
    notifyError(error, t('tags.photos_load_failed'))
  } finally {
    loaded.value = true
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

async function addMany(items: Array<{url: string} | {file: File}>) {
  if (!items.length || busy.value) return
  busy.value = true
  progress.value = {done: 0, total: items.length}
  let failed = 0
  try {
    for (const item of items) {
      try {
        const body: {url?: string; image?: string; source?: TagPhotoSource} = 'url' in item
          ? {url: item.url, source: 'url'}
          : {image: await readAsDataUrl(item.file), source: 'upload'}
        const res = await typedApi.addTagPhoto(props.tagId, body)
        setPhotos([...photos.value, res.data.photo])
      } catch (error) {
        failed += 1
        notifyError(error, t('tags.photos_add_failed'))
      }
      progress.value = {done: progress.value.done + 1, total: items.length}
    }
  } finally {
    busy.value = false
    progress.value = null
    if (failed < items.length) cacheStamp.value = Date.now()
  }
}

async function addFromLibrary(mediaIds: number[]) {
  if (!mediaIds.length || busy.value) return
  busy.value = true
  try {
    const res = await typedApi.addTagPhotosFromLibrary(props.tagId, mediaIds)
    const {added, skipped, limitReached} = res.data
    if (added.length) setPhotos([...photos.value, ...added])
    if (added.length) {
      setNotification({context: [props.tagName || `#${props.tagId}`], type: 'success', text: t('tags.photos_from_library_done', {count: added.length}, added.length)})
    }
    if (limitReached) setNotification({context: [props.tagName || `#${props.tagId}`], type: 'info', text: t('tags.photos_limit_reached')})
    else if (skipped) setNotification({context: [props.tagName || `#${props.tagId}`], type: 'info', text: t('tags.photos_from_library_skipped', {count: skipped}, skipped)})
  } catch (error) {
    notifyError(error, t('tags.photos_add_failed'))
  } finally {
    busy.value = false
  }
}

function replacePhoto(next: TagPhoto) {
  setPhotos(photos.value.map((photo) => photo.id === next.id ? next : photo))
}

async function toggleFavorite(photo: TagPhoto) {
  try {
    const res = await typedApi.updateTagPhoto(props.tagId, photo.id, {favorite: !photo.favorite})
    replacePhoto(res.data.photo)
  } catch (error) {
    notifyError(error, t('tags.photos_update_failed'))
  }
}

function openEdit(photo: TagPhoto) {
  editTarget.value = photo
  editCaption.value = photo.caption ?? ''
  editYear.value = photo.year == null ? '' : String(photo.year)
  editDialog.value = true
}

async function saveEdit() {
  const photo = editTarget.value
  if (!photo) return
  editDialog.value = false
  try {
    const res = await typedApi.updateTagPhoto(props.tagId, photo.id, {
      caption: editCaption.value.trim() || null,
      year: normalizeTagPhotoYear(editYear.value),
    })
    replacePhoto(res.data.photo)
  } catch (error) {
    notifyError(error, t('tags.photos_update_failed'))
  }
}

function imageFiles(list: FileList | File[] | null | undefined): File[] {
  return Array.from(list ?? []).filter((file) => file.type.startsWith('image/'))
}

async function onFilesPicked(event: Event) {
  const input = event.target as HTMLInputElement
  const files = imageFiles(input.files)
  input.value = ''
  await addMany(files.map((file) => ({file})))
}

async function addFromUrl() {
  const url = urlValue.value.trim()
  if (!url) return
  urlDialog.value = false
  urlValue.value = ''
  await addMany([{url}])
}

function onFilesDragEnter(event: DragEvent) {
  if (dragIndex.value !== null || !event.dataTransfer?.types.includes('Files')) return
  fileDragDepth += 1
  draggingFiles.value = true
}

function onFilesDragLeave() {
  if (dragIndex.value !== null) return
  fileDragDepth = Math.max(0, fileDragDepth - 1)
  if (fileDragDepth === 0) draggingFiles.value = false
}

async function onFilesDrop(event: DragEvent) {
  fileDragDepth = 0
  draggingFiles.value = false
  if (dragIndex.value !== null) return
  await addMany(imageFiles(event.dataTransfer?.files).map((file) => ({file})))
}


async function removePhoto(photo: TagPhoto) {
  try {
    await typedApi.deleteTagPhoto(props.tagId, photo.id)
    setPhotos(photos.value.filter((item) => item.id !== photo.id))
  } catch (error) {
    notifyError(error, t('tags.photos_delete_failed'))
  }
}

async function applyOrder(next: TagPhoto[]) {
  const previous = photos.value
  setPhotos(next)
  try {
    await typedApi.reorderTagPhotos(props.tagId, next.map((photo) => photo.id))
  } catch (error) {
    setPhotos(previous)
    notifyError(error, t('tags.photos_reorder_failed'))
  }
}

function moveToStart(index: number) {
  const next = [...photos.value]
  const [photo] = next.splice(index, 1)
  next.unshift(photo)
  void applyOrder(next)
}

function onDragStart(event: DragEvent, index: number) {
  dragIndex.value = index
  event.dataTransfer?.setData('text/plain', String(photos.value[index]?.id ?? ''))
  if (event.dataTransfer) event.dataTransfer.effectAllowed = 'move'
}

function onDragOver(index: number) {
  if (dragIndex.value !== null) dropIndex.value = index
}

function onDrop(index: number) {
  const from = dragIndex.value
  resetDrag()
  if (from === null || from === index) return
  const next = [...photos.value]
  const [photo] = next.splice(from, 1)
  next.splice(index, 0, photo)
  void applyOrder(next)
}

function resetDrag() {
  dragIndex.value = null
  dropIndex.value = null
}

/** Opens the photos in the built-in image viewer. */
function openLightbox(index: number) {
  if (!entries.value.length) return
  eventBus.emit('viewImage', {sources: entries.value, index})
}

watch(years, (list) => {
  if (yearFilter.value != null && !list.includes(yearFilter.value)) yearFilter.value = null
})

watch(() => props.tagId, () => {
  loaded.value = false
  void load()
})

onMounted(load)

defineExpose({reload: load})
</script>

<style scoped>
.tag-photos {
  position: relative;
  padding: 16px 16px 24px;
}

.tag-photos--dragging-files::after {
  content: '';
  position: absolute;
  inset: 0;
  border: 2px dashed rgb(var(--v-theme-primary));
  border-radius: 16px;
  background: rgba(var(--v-theme-primary), 0.06);
  pointer-events: none;
}

.tag-photos__toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-bottom: 16px;
}

.tag-photos__empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 48px 16px;
  text-align: center;
}

.tag-photos__grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(160px, 1fr));
  gap: 12px;
}

.tag-photos__item {
  position: relative;
  border-radius: 12px;
  overflow: hidden;
  cursor: grab;
  outline: 2px solid transparent;
}

.tag-photos__item--drop {
  outline-color: rgb(var(--v-theme-primary));
}

.tag-photos__image {
  cursor: zoom-in;
}

.tag-photos__slots {
  position: absolute;
  left: 6px;
  top: 6px;
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  max-width: calc(100% - 12px);
}

.tag-photos__bulk {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px;
  margin: -4px 0 12px;
}

.tag-photos__item--selected {
  outline-color: rgb(var(--v-theme-primary));
}

.tag-photos__check {
  position: absolute;
  top: 6px;
  left: 6px;
  border-radius: 50%;
  background: rgb(var(--v-theme-surface));
  pointer-events: none;
}

.tag-photos__face {
  position: absolute;
  right: 6px;
  bottom: 6px;
  padding: 2px;
  border-radius: 50%;
  background: rgb(var(--v-theme-surface));
  pointer-events: auto;
}

.tag-photos__credit {
  position: absolute;
  right: 6px;
  bottom: 6px;
}

.tag-photos__credit--shifted {
  right: 32px;
}

.tag-photos__year {
  max-width: 140px;
}

.tag-photos__favorite {
  position: absolute;
  top: 6px;
  left: 6px;
  opacity: 0;
  transition: opacity 0.15s;
}

.tag-photos__favorite--on,
.tag-photos__item:hover .tag-photos__favorite,
.tag-photos__item:focus-within .tag-photos__favorite {
  opacity: 1;
}

.tag-photos__info {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  display: flex;
  gap: 6px;
  align-items: baseline;
  padding: 16px 8px 6px;
  color: #fff;
  font-size: 12px;
  background: linear-gradient(transparent, rgba(0, 0, 0, 0.65));
  pointer-events: none;
}

.tag-photos__year-badge {
  font-weight: 600;
}

.tag-photos__caption {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tag-photos__actions {
  position: absolute;
  top: 6px;
  right: 6px;
  display: flex;
  gap: 4px;
  opacity: 0;
  transition: opacity 0.15s;
}

.tag-photos__item:hover .tag-photos__actions,
.tag-photos__item:focus-within .tag-photos__actions {
  opacity: 1;
}
</style>
