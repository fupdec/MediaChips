<template>
  <v-container class="page-galleries items-layout-container">
    <PageControlDeck
      class="page-galleries__deck"
      icon="image-album"
      :title="t('navigation.galleries')"
      :loading="scanning || syncing"
    >
      <template v-if="loaded && total > 0" #badges>
        <span class="items-page-header__meta">
          <AnimatedNumber :value="total"/>
        </span>
      </template>

      <template #controls>
        <!-- Each gallery sort has a fixed order, so the direction is shown but cannot be flipped. -->
        <DeckSortPicker
          :model-value="sort"
          :items="sortOptions"
          :direction="sort === 'title' ? 'asc' : 'desc'"
          :has-direction="false"
          @update:model-value="sort = $event as GallerySort"
        />

        <v-btn
          v-tooltip:top="t('galleries.rescan')"
          :aria-label="t('galleries.rescan')"
          :loading="scanning"
          color="primary"
          variant="tonal"
          size="small"
          icon
          @click="rescan"
        >
          <v-icon size="18">mdi-refresh</v-icon>
        </v-btn>

        <v-btn
          v-tooltip:top="t('appbar.buttons.filter')"
          :aria-label="t('appbar.buttons.filter')"
          :aria-pressed="filtersOpen ? 'true' : 'false'"
          color="primary"
          :variant="filtersOpen ? 'flat' : 'tonal'"
          size="small"
          icon
          @click="filtersOpen = !filtersOpen"
        >
          <v-badge
            v-if="activeFiltersCount > 0"
            :content="activeFiltersCount"
            color="secondary"
            floating
          >
            <v-icon size="18">mdi-filter-outline</v-icon>
          </v-badge>
          <v-icon v-else size="18">mdi-filter-outline</v-icon>
        </v-btn>
      </template>

      <!-- No expand-transition: panels in the control deck open instantly (as on media/tags). -->
      <div v-if="filtersOpen" class="items-control-deck__section page-galleries__filters">
        <v-text-field
          v-model="query"
          :placeholder="t('galleries.search')"
          :aria-label="t('galleries.search')"
          prepend-inner-icon="mdi-magnify"
          variant="outlined"
          density="compact"
          color="primary"
          bg-color="surface"
          rounded="lg"
          hide-details
          single-line
          clearable
          class="page-galleries__search"
        />
        <v-autocomplete
          v-model="tagId"
          :items="performerOptions"
          item-title="name"
          item-value="id"
          :placeholder="t('galleries.performer')"
          :aria-label="t('galleries.performer')"
          prepend-inner-icon="mdi-account-outline"
          variant="outlined"
          density="compact"
          color="primary"
          bg-color="surface"
          rounded="lg"
          hide-details
          single-line
          clearable
          class="page-galleries__performer"
        />
        <v-chip
          :color="favoritesOnly ? 'error' : undefined"
          :variant="favoritesOnly ? 'flat' : 'tonal'"
          :prepend-icon="favoritesOnly ? 'mdi-heart' : 'mdi-heart-outline'"
          @click="favoritesOnly = !favoritesOnly"
        >
          {{ t('galleries.favorites') }}
        </v-chip>
        <v-btn
          v-if="hasFilters"
          variant="text"
          size="small"
          prepend-icon="mdi-filter-remove-outline"
          @click="resetFilters"
        >
          {{ t('common.reset') }}
        </v-btn>
      </div>
    </PageControlDeck>

    <div
      v-if="showSkeletons"
      class="page-galleries__grid"
      :aria-busy="true"
    >
      <div v-for="n in SKELETON_COUNT" :key="n" class="page-galleries__card page-galleries__card--skeleton">
        <v-skeleton-loader type="image" class="page-galleries__cover page-galleries__skeleton-cover"/>
        <v-skeleton-loader type="text" class="page-galleries__skeleton-text"/>
      </div>
    </div>

    <div v-else-if="loaded && !items.length" class="page-galleries__empty text-medium-emphasis">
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
import {computed, onBeforeUnmount, onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useDisplay} from 'vuetify'
import {useAppStore} from '@/stores/app'
import {useDialogsStore} from '@/stores/dialogs'
import {useItemsStore} from '@/stores/items'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import PageControlDeck from '@/components/elements/PageControlDeck.vue'
import DeckSortPicker from '@/components/elements/DeckSortPicker.vue'
import AnimatedNumber from '@/components/elements/AnimatedNumber.vue'
import {pickerOption} from '@/utils/pagePickerField'
import {typedApi} from '@/services/typedApi'
import {setNotification} from '@/services/notificationService'
import {ensureGalleriesSynced, gallerySyncChangedList} from '@/utils/gallerySync'
import {resolveMediaThumbDisplayUrl} from '@/utils/thumbSource'
import DialogGallery from '@/components/galleries/DialogGallery.vue'
import DialogPickImages from '@/components/galleries/DialogPickImages.vue'
import {GALLERY_SORTS, type GalleryListItem, type GallerySort} from '@shared/galleries'

const PAGE_SIZE = 60
const SKELETON_COUNT = 18

const {t} = useI18n()
const appStore = useAppStore()
const dialogsStore = useDialogsStore()
const itemsStore = useItemsStore()
const {smAndDown} = useDisplay()

const items = ref<GalleryListItem[]>([])
const total = ref(0)
const loaded = ref(false)
const loading = ref(false)
const scanning = ref(false)
/** First-visit sync of folder/zip galleries before the list can be loaded. */
const syncing = ref(false)
const query = ref('')
const tagId = ref<number | null>(null)
const sort = ref<GallerySort>('newest')
const favoritesOnly = ref(false)
const dialog = ref(false)
/** The "New gallery" button lives in the app bar, so the dialog flag is in the dialogs store. */
const newOpen = computed({
  get: () => dialogsStore.galleryCreate.show,
  set: (value: boolean) => { dialogsStore.galleryCreate.show = value },
})
const filtersOpen = ref(false)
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

const SORT_ICONS: Record<GallerySort, string> = {
  newest: 'clock-outline',
  title: 'sort-alphabetical-variant',
  rating: 'star-outline',
  images: 'image-multiple-outline',
  date: 'calendar-blank-outline',
}
const sortOptions = computed(() =>
  GALLERY_SORTS.map((value) => pickerOption(value, t(`galleries.sort_${value}`), SORT_ICONS[value])))
const activeFiltersCount = computed(() =>
  [query.value.trim(), tagId.value, favoritesOnly.value].filter(Boolean).length)
const hasFilters = computed(() => activeFiltersCount.value > 0)
/** Placeholder cards while nothing is shown yet (first load, or a rescan of an empty list). */
const showSkeletons = computed(() => !items.value.length && (!loaded.value || loading.value || scanning.value))

function resetFilters() {
  query.value = ''
  tagId.value = null
  favoritesOnly.value = false
}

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

async function fetchPage(offset: number, limit = PAGE_SIZE) {
  const seq = ++requestSeq
  loading.value = true
  try {
    const res = await typedApi.listGalleries({
      q: query.value.trim() || undefined,
      tagId: tagId.value ?? undefined,
      sort: sort.value,
      favorite: favoritesOnly.value,
      limit,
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
/** Reload as many galleries as are shown now, so a background refresh does not cut the list short. */
const reloadKeepingCount = () => fetchPage(0, Math.max(items.value.length, PAGE_SIZE))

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
  // The app bar picks its buttons by the items type; galleries are not an items page.
  if (itemsStore.type) {
    itemsStore.clearSelection()
    itemsStore.type = ''
  }
  // Show what the database already has right away; the folder scan runs behind it and the
  // list is reloaded only when the scan actually changed something.
  syncing.value = true
  const changes = ensureGalleriesSynced().finally(() => { syncing.value = false })
  await reload()
  if (gallerySyncChangedList(await changes)) await reloadKeepingCount()
})
onBeforeUnmount(() => {
  dialogsStore.galleryCreate.show = false
})
</script>

<style scoped>
.page-galleries__filters {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  padding: 10px var(--deck-pad-x, 14px);
}

.page-galleries__search {
  flex: 1 1 240px;
  max-width: 360px;
}

.page-galleries__performer {
  flex: 1 1 200px;
  max-width: 280px;
}

@media (max-width: 959px) {
  .page-galleries__search,
  .page-galleries__performer {
    max-width: none;
  }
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

.page-galleries__card--skeleton {
  cursor: default;
}

.page-galleries__skeleton-cover {
  aspect-ratio: 3 / 4;
  overflow: hidden;
}

.page-galleries__skeleton-cover :deep(.v-skeleton-loader__image) {
  height: 100%;
}

.page-galleries__skeleton-text {
  background: transparent;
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
