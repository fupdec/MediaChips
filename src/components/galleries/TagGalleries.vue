<template>
  <div class="tag-galleries">
    <div class="tag-galleries__toolbar">
      <v-btn color="primary" variant="tonal" prepend-icon="mdi-plus" @click="openPicker">
        {{ t('galleries.link') }}
      </v-btn>
      <v-btn variant="text" prepend-icon="mdi-image-multiple-outline" :loading="creating" @click="createFromTagged">
        {{ t('galleries.from_tagged') }}
      </v-btn>
      <v-progress-circular v-if="loading" indeterminate size="20" width="2" />
    </div>

    <div v-if="loaded && !items.length" class="tag-galleries__empty text-medium-emphasis">
      <v-icon size="40">mdi-image-album</v-icon>
      <div>{{ t('galleries.empty') }}</div>
    </div>

    <div v-else class="tag-galleries__grid">
      <div
        v-for="item in items"
        :key="item.id"
        class="tag-galleries__card"
        tabindex="0"
        role="button"
        @click="open(item.id)"
        @keydown.enter="open(item.id)"
      >
        <v-img :src="coverSrc(item)" :aspect-ratio="3 / 4" cover class="tag-galleries__cover" />
        <div class="tag-galleries__caption">
          <div class="tag-galleries__title" :title="item.title">{{ item.title }}</div>
          <div class="text-caption text-medium-emphasis">{{ t('galleries.image_count', {count: item.imageCount}, item.imageCount) }}</div>
        </div>
      </div>
    </div>

    <DialogGallery
      v-model="dialog"
      :gallery-id="openId"
      @changed="onChanged"
    />

    <v-dialog v-model="picker" :fullscreen="smAndDown" scrollable width="800">
      <v-card rounded="xl">
        <DialogHeader icon="image-album" :header="t('galleries.link')" closable @close="picker = false" />
        <v-card-text class="pa-4">
          <v-text-field
            v-model="pickerQuery"
            :placeholder="t('galleries.search')"
            prepend-inner-icon="mdi-magnify"
            variant="outlined"
            density="comfortable"
            rounded="lg"
            hide-details
            autofocus
            clearable
            class="mb-4"
          />
          <div v-if="pickerLoaded && !candidates.length" class="text-medium-emphasis">{{ t('galleries.nothing_to_link') }}</div>
          <div class="tag-galleries__grid tag-galleries__grid--picker">
            <div
              v-for="item in candidates"
              :key="item.id"
              class="tag-galleries__card"
              tabindex="0"
              role="button"
              @click="link(item)"
              @keydown.enter="link(item)"
            >
              <v-img :src="coverSrc(item)" :aspect-ratio="1" cover class="tag-galleries__cover" />
              <div class="tag-galleries__caption">
                <div class="tag-galleries__title" :title="item.title">{{ item.title }}</div>
                <div class="text-caption text-medium-emphasis">{{ t('galleries.image_count', {count: item.imageCount}, item.imageCount) }}</div>
              </div>
            </div>
          </div>
        </v-card-text>
      </v-card>
    </v-dialog>
  </div>
</template>

<script setup lang="ts">
import {onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useDisplay} from 'vuetify'
import {useAppStore} from '@/stores/app'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import {typedApi} from '@/services/typedApi'
import {setNotification} from '@/services/notificationService'
import {ensureGalleriesSynced, gallerySyncChangedList} from '@/utils/gallerySync'
import {getTagImagesPref} from '@/utils/galleryPrefs'
import {resolveMediaThumbDisplayUrl} from '@/utils/thumbSource'
import type {GalleryListItem} from '@shared/galleries'
import DialogGallery from '@/components/galleries/DialogGallery.vue'

const props = defineProps<{
  tagId: number
}>()

const emit = defineEmits<{
  count: [count: number]
}>()

const {t} = useI18n()
const appStore = useAppStore()
const {smAndDown} = useDisplay()

const items = ref<GalleryListItem[]>([])
const loaded = ref(false)
const loading = ref(false)
const dialog = ref(false)
const openId = ref<number | null>(null)
const picker = ref(false)
const creating = ref(false)
const pickerQuery = ref('')
const pickerLoaded = ref(false)
const candidates = ref<GalleryListItem[]>([])
let pickerTimer: ReturnType<typeof setTimeout> | null = null

const coverSrc = (item: GalleryListItem) =>
  item.coverMediaId == null ? '' : (resolveMediaThumbDisplayUrl(appStore.mediaPath, 'images', item.coverMediaId) ?? '')

function notifyError(error: unknown) {
  setNotification({
    type: 'error',
    title: t('common.error'),
    text: error instanceof Error ? error.message : t('common.unknown'),
  })
}

async function fetchList(tagId: number) {
  const res = await typedApi.listGalleries({tagId, limit: 500})
  if (props.tagId !== tagId) return
  items.value = res.data.items
  emit('count', res.data.total)
}

async function load() {
  const tagId = props.tagId
  if (!tagId) return
  loading.value = true
  // The folder scan runs behind the list; it is re-read only when the scan changed something.
  const changes = ensureGalleriesSynced()
  try {
    await fetchList(tagId)
  } catch (error) {
    notifyError(error)
  } finally {
    loading.value = false
    loaded.value = true
  }
  if (!gallerySyncChangedList(await changes)) return
  try {
    await fetchList(tagId)
  } catch (error) {
    notifyError(error)
  }
}

/** Collects the library images already tagged with this performer into one hand-made gallery. */
async function createFromTagged() {
  if (creating.value) return
  creating.value = true
  try {
    const res = await typedApi.createGalleryFromTag(props.tagId)
    await load()
    open(res.data.gallery.id)
  } catch (error) {
    const status = (error as {response?: {status?: number}})?.response?.status
    if (status === 400) {
      setNotification({type: 'info', text: t('galleries.no_tagged_images')})
    } else {
      notifyError(error)
    }
  } finally {
    creating.value = false
  }
}

function open(id: number) {
  openId.value = id
  dialog.value = true
}

/** The dialog edited the gallery: refresh the card, or drop it when it was hidden or unlinked from this tag. */
function onChanged(gallery: GalleryListItem | null) {
  if (!gallery || !gallery.tagIds.includes(props.tagId)) {
    void load()
    return
  }
  items.value = items.value.map((item) => (item.id === gallery.id ? gallery : item))
}

async function loadCandidates() {
  try {
    const res = await typedApi.listGalleries({q: pickerQuery.value || undefined, limit: 60})
    candidates.value = res.data.items.filter((item) => !item.tagIds.includes(props.tagId))
  } catch (error) {
    notifyError(error)
  } finally {
    pickerLoaded.value = true
  }
}

async function openPicker() {
  picker.value = true
  pickerLoaded.value = false
  await ensureGalleriesSynced()
  await loadCandidates()
}

async function link(item: GalleryListItem) {
  try {
    const res = await typedApi.setGalleryTags(item.id, [...item.tagIds, props.tagId], getTagImagesPref())
    if (res.data.tagged > 0) {
      setNotification({type: 'success', text: t('galleries.images_tagged', {count: res.data.tagged}, res.data.tagged)})
    }
    candidates.value = candidates.value.filter((candidate) => candidate.id !== item.id)
    await load()
  } catch (error) {
    notifyError(error)
  }
}

watch(pickerQuery, () => {
  if (!picker.value) return
  if (pickerTimer) clearTimeout(pickerTimer)
  pickerTimer = setTimeout(loadCandidates, 250)
})

watch(() => props.tagId, () => {
  loaded.value = false
  void load()
})

onMounted(load)
</script>

<style scoped>
.tag-galleries {
  padding: 16px 16px 24px;
}

.tag-galleries__toolbar {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-bottom: 16px;
}

.tag-galleries__empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 48px 16px;
  text-align: center;
}

.tag-galleries__grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
  gap: 16px;
}

.tag-galleries__grid--picker {
  grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
}

.tag-galleries__card {
  cursor: pointer;
  border-radius: 12px;
  outline: none;
}

.tag-galleries__card:focus-visible {
  outline: 2px solid rgb(var(--v-theme-primary));
}

.tag-galleries__cover {
  border-radius: 12px;
}

.tag-galleries__caption {
  padding: 6px 2px 0;
}

.tag-galleries__title {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-weight: 500;
}
</style>
