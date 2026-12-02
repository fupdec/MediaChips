<template>
  <v-dialog
    :model-value="modelValue"
    :fullscreen="smAndDown"
    width="1200"
    scrollable
    @update:model-value="emit('update:modelValue', $event)"
  >
    <v-card v-if="gallery" rounded="xl" class="dialog-gallery">
      <DialogHeader
        icon="image-album"
        :header="gallery.title"
        :subheader="t('galleries.image_count', {count: total}, total)"
        :buttons="headerButtons"
        closable
        @close="emit('update:modelValue', false)"
      />

      <v-card-text class="dialog-gallery__body pa-4">
        <v-text-field
          v-model="title"
          :placeholder="t('galleries.title_label')"
          variant="outlined"
          density="comfortable"
          rounded="lg"
          hide-details
          class="mb-4"
          @blur="saveTitle"
          @keydown.enter.prevent="($event.target as HTMLInputElement).blur()"
        />

        <div class="dialog-gallery__meta text-medium-emphasis">
          <span v-if="gallery.path" class="dialog-gallery__path" :title="gallery.path">{{ gallery.path }}</span>
        </div>

        <div class="dialog-gallery__tag-images">
          <v-checkbox
            v-model="tagImages"
            :label="t('galleries.tag_images')"
            density="compact"
            hide-details
          />
          <v-btn
            v-if="gallery.tagIds.length"
            variant="text"
            size="small"
            prepend-icon="mdi-tag-multiple-outline"
            :loading="tagging"
            @click="tagImagesNow"
          >
            {{ t('galleries.tag_images_now') }}
          </v-btn>
        </div>

        <div class="dialog-gallery__performers">
          <v-chip
            v-for="tagId in gallery.tagIds"
            :key="tagId"
            closable
            size="small"
            @click:close="removeTag(tagId)"
          >
            {{ tagName(tagId) }}
          </v-chip>
          <v-autocomplete
            v-model="addedTag"
            :items="performerOptions"
            item-title="name"
            item-value="id"
            :label="t('galleries.add_performer')"
            density="compact"
            variant="outlined"
            hide-details
            clearable
            class="dialog-gallery__add-performer"
            @update:model-value="addTag"
          />
        </div>

        <div class="dialog-gallery__grid">
          <v-img
            v-for="(image, index) in images"
            :key="image.mediaId"
            :src="thumbSrc(image.mediaId)"
            :draggable="isManual"
            @dragstart="onDragStart($event, index)"
            @dragover.prevent="onDragOver(index)"
            @drop.prevent="onDrop(index)"
            @dragend="resetDrag"
            :aspect-ratio="1"
            cover
            class="dialog-gallery__thumb"
            :class="{
              'dialog-gallery__thumb--cover': image.mediaId === gallery.coverMediaId,
              'dialog-gallery__thumb--drop': dropIndex === index && dragIndex !== index,
            }"
            @click="openLightbox(index)"
          >
            <v-btn
              v-if="isManual && index > 0"
              class="dialog-gallery__first-btn"
              icon="mdi-arrow-collapse-left"
              size="x-small"
              variant="flat"
              :title="t('galleries.move_first')"
              :aria-label="t('galleries.move_first')"
              @click.stop="moveToStart(index)"
            />
            <v-btn
              v-if="isManual"
              class="dialog-gallery__remove-btn"
              icon="mdi-close"
              size="x-small"
              variant="flat"
              color="error"
              :title="t('galleries.remove_image')"
              :aria-label="t('galleries.remove_image')"
              @click.stop="removeImage(image.mediaId)"
            />
            <v-btn
              class="dialog-gallery__cover-btn"
              icon="mdi-image-check-outline"
              size="x-small"
              variant="flat"
              :title="t('galleries.set_cover')"
              :aria-label="t('galleries.set_cover')"
              @click.stop="setCover(image.mediaId)"
            />
          </v-img>
        </div>

        <div v-if="images.length < total" class="dialog-gallery__more">
          <v-btn variant="tonal" :loading="loadingMore" @click="loadMore">
            {{ t('galleries.load_more') }}
          </v-btn>
        </div>
      </v-card-text>
    </v-card>

    <DialogPickImages
      v-model="pickerOpen"
      :exclude="images.map((image) => image.mediaId)"
      @picked="addImages"
    />

  </v-dialog>
</template>

<script setup lang="ts">
import {computed, ref, watch} from 'vue'
import {useDisplay} from 'vuetify'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {typedApi} from '@/services/typedApi'
import {loadFullImageDisplayUrl} from '@/utils/imageSource'
import {setNotification} from '@/services/notificationService'
import {useEventBus} from '@/utils/eventBus'
import {resolveMediaThumbDisplayUrl} from '@/utils/thumbSource'
import type {GalleryListItem} from '@shared/galleries'
import {getTagImagesPref, setTagImagesPref} from '@/utils/galleryPrefs'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import DialogPickImages from '@/components/galleries/DialogPickImages.vue'

const PAGE_SIZE = 120

const props = defineProps<{
  modelValue: boolean
  galleryId: number | null
}>()

const emit = defineEmits<{
  'update:modelValue': [value: boolean]
  /** The gallery was edited, hidden or its performers changed. */
  changed: [gallery: GalleryListItem | null]
}>()

const {t} = useI18n()
const appStore = useAppStore()
const {smAndDown} = useDisplay()
const eventBus = useEventBus()

const gallery = ref<GalleryListItem | null>(null)
const title = ref('')
const images = ref<Array<{mediaId: number; path: string; sortOrder: number}>>([])
const total = ref(0)
const loadingMore = ref(false)
const addedTag = ref<number | null>(null)
const pickerOpen = ref(false)
const tagImages = ref(getTagImagesPref())
const tagging = ref(false)
const dragIndex = ref<number | null>(null)
const dropIndex = ref<number | null>(null)
const openingViewer = ref(false)

const isManual = computed(() => gallery.value?.kind === 'manual')

const headerButtons = computed(() => [
  ...(isManual.value
    ? [{icon: 'image-plus', text: t('galleries.add_images'), action: () => { pickerOpen.value = true }}]
    : []),
  {
    icon: gallery.value?.favorite ? 'heart' : 'heart-outline',
    title: t('galleries.favorite'),
    color: gallery.value?.favorite ? 'error' : undefined,
    outlined: true,
    action: toggleFavorite,
  },
  {
    icon: isManual.value ? 'delete-outline' : 'eye-off-outline',
    text: isManual.value ? t('galleries.delete') : t('galleries.hide'),
    color: 'error',
    outlined: true,
    action: hideGallery,
  },
])

const performerOptions = computed(() => {
  const personMetaIds = new Set(
    appStore.meta.filter((meta) => meta.categoryKind === 'person').map((meta) => meta.id),
  )
  const linked = new Set(gallery.value?.tagIds ?? [])
  return appStore.tags
    .filter((tag) => tag.metaId != null && personMetaIds.has(tag.metaId) && !linked.has(Number(tag.id)))
    .map((tag) => ({id: Number(tag.id), name: String(tag.name ?? '')}))
})

const tagName = (id: number) => appStore.getTagById(id)?.name ?? `#${id}`
const thumbSrc = (mediaId: number) => resolveMediaThumbDisplayUrl(appStore.mediaPath, 'images', mediaId) ?? ''
const fileName = (imagePath: string) => imagePath.replace(/\\/g, '/').split('/').pop() ?? imagePath

function notifyError(error: unknown) {
  setNotification({
    type: 'error',
    title: t('common.error'),
    text: error instanceof Error ? error.message : t('common.unknown'),
  })
}

function notifyTagged(count: number) {
  if (count > 0) {
    setNotification({type: 'success', text: t('galleries.images_tagged', {count}, count)})
  }
}

async function tagImagesNow() {
  if (!gallery.value || tagging.value) return
  tagging.value = true
  try {
    const res = await typedApi.applyGalleryTags(gallery.value.id)
    setNotification({
      type: 'success',
      text: res.data.tagged > 0
        ? t('galleries.images_tagged', {count: res.data.tagged}, res.data.tagged)
        : t('galleries.images_already_tagged'),
    })
  } catch (error) {
    notifyError(error)
  } finally {
    tagging.value = false
  }
}

watch(tagImages, setTagImagesPref)

function setGallery(next: GalleryListItem) {
  gallery.value = next
  title.value = next.title
  emit('changed', next)
}

async function load() {
  gallery.value = null
  images.value = []
  total.value = 0
  if (!props.galleryId) return
  try {
    const [item, page] = await Promise.all([
      typedApi.getGallery(props.galleryId),
      typedApi.listGalleryImages(props.galleryId, {limit: PAGE_SIZE}),
    ])
    images.value = page.data.images
    total.value = page.data.total
    gallery.value = item.data.gallery
    title.value = item.data.gallery.title
  } catch (error) {
    notifyError(error)
    emit('update:modelValue', false)
  }
}

async function loadMore() {
  if (!props.galleryId || loadingMore.value) return
  loadingMore.value = true
  try {
    const page = await typedApi.listGalleryImages(props.galleryId, {limit: PAGE_SIZE, offset: images.value.length})
    images.value = [...images.value, ...page.data.images]
    total.value = page.data.total
  } catch (error) {
    notifyError(error)
  } finally {
    loadingMore.value = false
  }
}

async function patch(body: Parameters<typeof typedApi.updateGallery>[1]) {
  if (!gallery.value) return
  try {
    const res = await typedApi.updateGallery(gallery.value.id, body)
    setGallery(res.data.gallery)
  } catch (error) {
    notifyError(error)
  }
}

async function saveTitle() {
  const next = title.value.trim()
  if (!gallery.value) return
  if (!next) {
    title.value = gallery.value.title
    return
  }
  if (next !== gallery.value.title) await patch({title: next})
}

const toggleFavorite = () => patch({favorite: !gallery.value?.favorite})
const setCover = (mediaId: number) => patch({coverMediaId: mediaId})

async function saveTags(tagIds: number[]) {
  if (!gallery.value) return
  try {
    const res = await typedApi.setGalleryTags(gallery.value.id, tagIds, tagImages.value)
    setGallery(res.data.gallery)
    notifyTagged(res.data.tagged)
  } catch (error) {
    notifyError(error)
  }
}

async function addTag(id: number | null) {
  if (id == null || !gallery.value) return
  addedTag.value = null
  await saveTags([...gallery.value.tagIds, id])
}

const removeTag = (id: number) => saveTags((gallery.value?.tagIds ?? []).filter((tagId) => tagId !== id))

async function hideGallery() {
  if (!gallery.value) return
  try {
    await typedApi.deleteGallery(gallery.value.id)
    emit('changed', null)
    emit('update:modelValue', false)
  } catch (error) {
    notifyError(error)
  }
}

/** Reloads the first page of images after the list changed (manual galleries only). */
async function refreshImages() {
  if (!gallery.value) return
  const loadedCount = Math.max(images.value.length, PAGE_SIZE)
  const page = await typedApi.listGalleryImages(gallery.value.id, {limit: loadedCount})
  images.value = page.data.images
  total.value = page.data.total
}

async function addImages(mediaIds: number[]) {
  if (!gallery.value || !mediaIds.length) return
  try {
    const res = await typedApi.addGalleryImages(gallery.value.id, mediaIds, tagImages.value)
    await refreshImages()
    setGallery(res.data.gallery)
    notifyTagged(res.data.tagged)
  } catch (error) {
    notifyError(error)
  }
}

async function removeImage(mediaId: number) {
  if (!gallery.value) return
  try {
    const res = await typedApi.removeGalleryImages(gallery.value.id, [mediaId])
    await refreshImages()
    setGallery(res.data.gallery)
  } catch (error) {
    notifyError(error)
  }
}

/** Applies a new order of the loaded images; the rest of the gallery follows them on the server. */
async function applyOrder(next: typeof images.value) {
  if (!gallery.value) return
  const previous = images.value
  images.value = next
  try {
    await typedApi.reorderGalleryImages(gallery.value.id, next.map((image) => image.mediaId))
  } catch (error) {
    images.value = previous
    notifyError(error)
  }
}

function moveToStart(index: number) {
  const next = [...images.value]
  const [image] = next.splice(index, 1)
  next.unshift(image)
  void applyOrder(next)
}

function onDragStart(event: DragEvent, index: number) {
  if (!isManual.value) return
  dragIndex.value = index
  if (event.dataTransfer) event.dataTransfer.effectAllowed = 'move'
}

function onDragOver(index: number) {
  if (dragIndex.value !== null) dropIndex.value = index
}

function onDrop(index: number) {
  const from = dragIndex.value
  resetDrag()
  if (from === null || from === index) return
  const next = [...images.value]
  const [image] = next.splice(from, 1)
  next.splice(index, 0, image)
  void applyOrder(next)
}

function resetDrag() {
  dragIndex.value = null
  dropIndex.value = null
}

/** Opens the whole gallery in the built-in image viewer, starting at the clicked image. */
async function openLightbox(index: number) {
  if (openingViewer.value) return
  openingViewer.value = true
  try {
    // The viewer needs the full list to move through it, not just the loaded page.
    while (gallery.value && images.value.length < total.value) {
      const before = images.value.length
      await loadMore()
      if (images.value.length === before) break
    }
    // Same source the viewer uses for library images (file served from anywhere, sized for display).
    const sources = await Promise.all(images.value.map(async (image) => ({
      src: await loadFullImageDisplayUrl({id: image.mediaId, path: image.path}),
      name: `${gallery.value?.title ?? ''} · ${fileName(image.path)}`.replace(/^ · /, ''),
    })))
    eventBus.emit('viewImage', {sources, index})
  } finally {
    openingViewer.value = false
  }
}

watch(() => [props.modelValue, props.galleryId] as const, ([open]) => {
  if (open) void load()
}, {immediate: true})
</script>

<style scoped>
.dialog-gallery__meta {
  display: flex;
  flex-wrap: wrap;
  gap: 12px;
  margin-bottom: 12px;
}

.dialog-gallery__path {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 100%;
}

.dialog-gallery__tag-images {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-bottom: 4px;
}

.dialog-gallery__performers {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-bottom: 16px;
}

.dialog-gallery__add-performer {
  max-width: 260px;
}

.dialog-gallery__grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
  gap: 8px;
}

.dialog-gallery__thumb {
  border-radius: 8px;
  cursor: zoom-in;
  outline: 2px solid transparent;
}

.dialog-gallery__thumb--cover {
  outline-color: rgb(var(--v-theme-primary));
}

.dialog-gallery__cover-btn {
  position: absolute;
  top: 4px;
  right: 4px;
  opacity: 0;
  transition: opacity 0.15s;
}

.dialog-gallery__thumb--drop {
  outline-color: rgb(var(--v-theme-secondary));
}

.dialog-gallery__first-btn {
  position: absolute;
  bottom: 4px;
  left: 4px;
  opacity: 0;
  transition: opacity 0.15s;
}

.dialog-gallery__thumb:hover .dialog-gallery__first-btn {
  opacity: 1;
}

.dialog-gallery__remove-btn {
  position: absolute;
  top: 4px;
  left: 4px;
  opacity: 0;
  transition: opacity 0.15s;
}

.dialog-gallery__thumb:hover .dialog-gallery__remove-btn,
.dialog-gallery__thumb:hover .dialog-gallery__cover-btn {
  opacity: 1;
}

.dialog-gallery__more {
  display: flex;
  justify-content: center;
  margin-top: 16px;
}
</style>
