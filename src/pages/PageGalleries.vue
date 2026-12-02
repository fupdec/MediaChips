<template>
  <v-container class="page-galleries">
    <div class="page-galleries__header">
      <div class="items-page-header__heading min-width-0">
        <v-icon class="items-page-header__icon" start>mdi-image-album</v-icon>
        <span class="items-page-header__name text-truncate">{{ t('navigation.galleries') }}</span>
        <span v-if="loaded" class="items-page-header__meta ms-3">{{ total.toLocaleString() }}</span>
      </div>
      <v-spacer />
      <v-btn color="primary" variant="flat" prepend-icon="mdi-plus" @click="newOpen = true">
        {{ t('galleries.new') }}
      </v-btn>
      <v-btn
        variant="tonal"
        prepend-icon="mdi-refresh"
        :loading="scanning"
        @click="rescan"
      >
        {{ t('galleries.rescan') }}
      </v-btn>
    </div>

    <div class="page-galleries__filters">
      <v-text-field
        v-model="query"
        :label="t('galleries.search')"
        prepend-inner-icon="mdi-magnify"
        variant="outlined"
        density="comfortable"
        hide-details
        clearable
        class="page-galleries__search"
      />
      <v-autocomplete
        v-model="tagId"
        :items="performerOptions"
        item-title="name"
        item-value="id"
        :label="t('galleries.performer')"
        variant="outlined"
        density="comfortable"
        hide-details
        clearable
        class="page-galleries__performer"
      />
      <v-select
        v-model="sort"
        :items="sortOptions"
        item-title="title"
        item-value="value"
        :label="t('galleries.sort')"
        variant="outlined"
        density="comfortable"
        hide-details
        class="page-galleries__sort"
      />
      <v-btn
        :color="favoritesOnly ? 'error' : undefined"
        :prepend-icon="favoritesOnly ? 'mdi-heart' : 'mdi-heart-outline'"
        :variant="favoritesOnly ? 'tonal' : 'outlined'"
        height="48"
        @click="favoritesOnly = !favoritesOnly"
      >
        {{ t('galleries.favorites') }}
      </v-btn>
    </div>

    <div v-if="loaded && !items.length" class="page-galleries__empty text-medium-emphasis">
      <v-icon size="48">mdi-image-album</v-icon>
      <div>{{ hasFilters ? t('galleries.no_matches') : t('galleries.library_empty') }}</div>
    </div>

    <div v-else class="page-galleries__grid">
      <div
        v-for="item in items"
        :key="item.id"
        class="page-galleries__card"
        tabindex="0"
        role="button"
        @click="open(item.id)"
        @keydown.enter="open(item.id)"
      >
        <v-img :src="coverSrc(item)" :aspect-ratio="3 / 4" cover class="page-galleries__cover">
          <v-icon v-if="item.favorite" class="page-galleries__heart" color="error" size="20">mdi-heart</v-icon>
        </v-img>
        <div class="page-galleries__caption">
          <div class="page-galleries__title" :title="item.title">{{ item.title }}</div>
          <div class="text-caption text-medium-emphasis">
            {{ t('galleries.image_count', {count: item.imageCount}, item.imageCount) }}
            <template v-if="item.tagIds.length"> · {{ performerNames(item) }}</template>
          </div>
        </div>
      </div>
    </div>

    <div v-if="items.length < total" class="page-galleries__more">
      <v-btn variant="tonal" :loading="loading" @click="loadMore">{{ t('galleries.load_more') }}</v-btn>
    </div>

    <DialogGallery v-model="dialog" :gallery-id="openId" @changed="onChanged" />

    <v-dialog v-model="newOpen" :fullscreen="smAndDown" scrollable width="560">
      <v-card rounded="xl">
        <DialogHeader
          icon="image-album"
          :header="t('galleries.new')"
          :buttons="newButtons"
          closable
          @close="newOpen = false"
        />
        <v-card-text class="pa-4">
          <v-text-field
            v-model="newTitle"
            :placeholder="t('galleries.title_label')"
            variant="outlined"
            density="comfortable"
            rounded="lg"
            hide-details
            autofocus
            class="mb-4"
            @keydown.enter="createGallery"
          />
          <v-btn variant="tonal" prepend-icon="mdi-image-plus" @click="newPicker = true">
            {{ t('galleries.pick_images') }}
          </v-btn>
          <span class="ms-3 text-medium-emphasis">{{ t('galleries.selected_count', {count: newMediaIds.length}, newMediaIds.length) }}</span>
        </v-card-text>
      </v-card>
    </v-dialog>
    <DialogPickImages v-model="newPicker" @picked="newMediaIds = $event" />
  </v-container>
</template>

<script setup lang="ts">
import {computed, onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useDisplay} from 'vuetify'
import {useAppStore} from '@/stores/app'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import {typedApi} from '@/services/typedApi'
import {setNotification} from '@/services/notificationService'
import {ensureGalleriesSynced} from '@/utils/gallerySync'
import {resolveMediaThumbDisplayUrl} from '@/utils/thumbSource'
import DialogGallery from '@/components/galleries/DialogGallery.vue'
import DialogPickImages from '@/components/galleries/DialogPickImages.vue'
import {GALLERY_SORTS, type GalleryListItem, type GallerySort} from '@shared/galleries'

const PAGE_SIZE = 60

const {t} = useI18n()
const appStore = useAppStore()
const {smAndDown} = useDisplay()

const items = ref<GalleryListItem[]>([])
const total = ref(0)
const loaded = ref(false)
const loading = ref(false)
const scanning = ref(false)
const query = ref('')
const tagId = ref<number | null>(null)
const sort = ref<GallerySort>('newest')
const favoritesOnly = ref(false)
const dialog = ref(false)
const newOpen = ref(false)
const newPicker = ref(false)
const newTitle = ref('')
const newMediaIds = ref<number[]>([])
const creating = ref(false)
const newButtons = computed(() => [{
  icon: 'plus',
  text: t('galleries.create'),
  color: 'success',
  variant: 'flat',
  disabled: !newTitle.value.trim(),
  loading: creating.value,
  action: createGallery,
}])
const openId = ref<number | null>(null)
let searchTimer: ReturnType<typeof setTimeout> | null = null
// Guards against a slow earlier request overwriting the result of a newer filter.
let requestSeq = 0

const sortOptions = computed(() => GALLERY_SORTS.map((value) => ({value, title: t(`galleries.sort_${value}`)})))
const hasFilters = computed(() => Boolean(query.value.trim() || tagId.value || favoritesOnly.value))

const performerOptions = computed(() => {
  const personMetaIds = new Set(
    appStore.meta.filter((meta) => meta.categoryKind === 'person').map((meta) => meta.id),
  )
  return appStore.tags
    .filter((tag) => tag.metaId != null && personMetaIds.has(tag.metaId))
    .map((tag) => ({id: Number(tag.id), name: String(tag.name ?? '')}))
})

const coverSrc = (item: GalleryListItem) =>
  item.coverMediaId == null ? '' : (resolveMediaThumbDisplayUrl(appStore.mediaPath, 'images', item.coverMediaId) ?? '')

const performerNames = (item: GalleryListItem) => {
  const names = item.tagIds.map((id) => appStore.getTagById(id)?.name).filter(Boolean) as string[]
  return names.length > 2 ? `${names.slice(0, 2).join(', ')} +${names.length - 2}` : names.join(', ')
}

function notifyError(error: unknown) {
  setNotification({
    type: 'error',
    title: t('common.error'),
    text: error instanceof Error ? error.message : t('common.unknown'),
  })
}

async function fetchPage(offset: number) {
  const seq = ++requestSeq
  loading.value = true
  try {
    const res = await typedApi.listGalleries({
      q: query.value.trim() || undefined,
      tagId: tagId.value ?? undefined,
      sort: sort.value,
      favorite: favoritesOnly.value,
      limit: PAGE_SIZE,
      offset,
    })
    if (seq !== requestSeq) return
    items.value = offset ? [...items.value, ...res.data.items] : res.data.items
    total.value = res.data.total
  } catch (error) {
    if (seq === requestSeq) notifyError(error)
  } finally {
    if (seq === requestSeq) {
      loading.value = false
      loaded.value = true
    }
  }
}

const reload = () => fetchPage(0)
const loadMore = () => fetchPage(items.value.length)

async function rescan() {
  scanning.value = true
  try {
    const res = await typedApi.syncGalleries({detect: 'untagged'})
    if (res.data.linked) {
      setNotification({type: 'success', text: t('galleries.performers_linked', {count: res.data.linked}, res.data.linked)})
    }
    await reload()
  } catch (error) {
    notifyError(error)
  } finally {
    scanning.value = false
  }
}

async function createGallery() {
  const title = newTitle.value.trim()
  if (!title || creating.value) return
  creating.value = true
  try {
    const res = await typedApi.createGallery({title, mediaIds: newMediaIds.value, tagIds: tagId.value ? [tagId.value] : undefined})
    newOpen.value = false
    newTitle.value = ''
    newMediaIds.value = []
    await reload()
    open(res.data.gallery.id)
  } catch (error) {
    notifyError(error)
  } finally {
    creating.value = false
  }
}

function open(id: number) {
  openId.value = id
  dialog.value = true
}

/** Edited or hidden in the dialog: refresh the list so sorting and filters stay right. */
function onChanged(gallery: GalleryListItem | null) {
  if (!gallery) {
    void reload()
    return
  }
  items.value = items.value.map((item) => (item.id === gallery.id ? gallery : item))
}

watch(query, () => {
  if (searchTimer) clearTimeout(searchTimer)
  searchTimer = setTimeout(reload, 250)
})
watch([tagId, sort, favoritesOnly], reload)

onMounted(async () => {
  await ensureGalleriesSynced()
  await reload()
})
</script>

<style scoped>
.page-galleries__header {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-bottom: 16px;
}

.page-galleries__filters {
  display: flex;
  flex-wrap: wrap;
  gap: 12px;
  margin-bottom: 20px;
}

.page-galleries__search {
  flex: 2 1 220px;
}

.page-galleries__performer,
.page-galleries__sort {
  flex: 1 1 180px;
}

.page-galleries__grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(190px, 1fr));
  gap: 16px;
}

.page-galleries__card {
  cursor: pointer;
  border-radius: 12px;
  outline: none;
}

.page-galleries__card:focus-visible {
  outline: 2px solid rgb(var(--v-theme-primary));
}

.page-galleries__cover {
  border-radius: 12px;
}

.page-galleries__heart {
  position: absolute;
  top: 8px;
  right: 8px;
}

.page-galleries__caption {
  padding: 6px 2px 0;
}

.page-galleries__title {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-weight: 500;
}

.page-galleries__empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 64px 16px;
  text-align: center;
}

.page-galleries__more {
  display: flex;
  justify-content: center;
  margin-top: 24px;
}
</style>
