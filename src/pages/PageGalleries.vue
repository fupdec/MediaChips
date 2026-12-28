<template>
  <v-container class="page-galleries items-layout-container">
    <PageControlDeck
      class="page-galleries__deck"
      icon="image-album"
      :title="t('navigation.galleries')"
      :loading="scanning || syncing"
      :panel-open="filtersOpen"
    >
      <template v-if="loaded && total > 0" #badges>
        <span class="items-page-header__meta">
          <AnimatedNumber :value="total"/>
        </span>
      </template>

      <template #controls="{inAppBar, labels, togglePanel, panelActive}">
        <PillSlider
          v-if="!smAndDown && !inAppBar"
          :model-value="size"
          :min="1"
          :max="6"
          :step="0.01"
          :aria-label="t('settings_labels.appearance.item_size')"
          v-tooltip:top="t('settings_labels.appearance.item_size')"
          class="page-galleries__size-slider"
          @update:model-value="onSizeChange"
        />

        <!-- Each gallery sort has a fixed order, so the direction is shown but cannot be flipped. -->
        <DeckSortPicker
          :compact="inAppBar"
          :labeled="labels"
          :model-value="sort"
          :items="sortOptions"
          :direction="sort === 'title' ? 'asc' : 'desc'"
          :has-direction="false"
          @update:model-value="sort = $event as GallerySort"
        />

        <AppBarButton
          v-if="labels"
          :action="rescan"
          :text="t('galleries.rescan')"
          icon="refresh"
          :loading="scanning"
        />
        <v-btn
          v-else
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

        <AppBarButton
          v-if="labels"
          :action="() => { filtersOpen = togglePanel(filtersOpen) }"
          :text="t('appbar.buttons.filter')"
          icon="filter-outline"
          :badge="activeFiltersCount"
          :active="panelActive(filtersOpen)"
        />
        <v-btn
          v-else
          v-tooltip:top="t('appbar.buttons.filter')"
          :aria-label="activeFiltersCount ? `${t('appbar.buttons.filter')} (${activeFiltersCount})` : t('appbar.buttons.filter')"
          :aria-pressed="panelActive(filtersOpen) ? 'true' : 'false'"
          color="primary"
          :variant="panelActive(filtersOpen) ? 'flat' : 'tonal'"
          size="small"
          icon
          @click="filtersOpen = togglePanel(filtersOpen)"
        >
          <v-badge
            v-if="activeFiltersCount > 0"
            :content="activeFiltersCount"
            :dot="inAppBar"
            :location="inAppBar ? 'bottom end' : 'top end'"
            :offset-x="inAppBar ? -4 : 0"
            :offset-y="inAppBar ? -4 : 0"
            color="secondary"
            :floating="!inAppBar"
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

    <ItemsBrowseSkeleton
      v-if="showSkeletons"
      class="items-page-grid"
      :size="size"
      gap-size="auto"
      :view="1"
      items-type="tag"
      :image-aspect-ratio="COVER_ASPECT"
    />

    <div
      v-else-if="items.length"
      ref="gridRef"
      class="items-page-grid card-grid item__size-3 gap-size-xs"
      :style="gridStyle"
    >
      <GalleryCard
        v-for="item in items"
        :key="item.id"
        :gallery="item"
        :subtitle="cardSubtitle(item)"
        :aspect-ratio="COVER_ASPECT"
        @open="open(item.id)"
        @changed="onCardChanged"
      />
    </div>

    <div v-else-if="loaded" class="layout-img">
      <v-img
        :src="hasFilters ? '/images/filters/filters-none.svg' : '/images/no-data.svg'"
        max-height="40vh"
        class="my-4"
        contain
      />
      <div class="text-medium-emphasis mb-4">{{ hasFilters ? t('galleries.no_matches') : t('galleries.library_empty') }}</div>
      <div v-if="hasFilters" class="d-flex justify-center">
        <v-btn color="primary" variant="flat" rounded="xl" @click="resetFilters">
          <v-icon start>mdi-filter-off</v-icon>
          {{ t('common.reset') }}
        </v-btn>
      </div>
    </div>

    <div
      v-if="items.length && items.length < total"
      class="infinite-loader-full-height"
    >
      <Loading v-intersect="onInfiniteIntersect"/>
    </div>
    <div
      v-else-if="items.length && mainScrollOverflowing"
      class="scroll-top-after-items d-flex justify-center my-8"
    >
      <v-btn color="primary" rounded variant="outlined" @click="scrollTop">
        <v-icon start>mdi-format-vertical-align-top</v-icon>
        {{ t('items.scroll_to_top') }}
      </v-btn>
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
import AppBarButton from '@/components/app/appbar/AppBarButton.vue'
import {useAppStore} from '@/stores/app'
import {useDialogsStore} from '@/stores/dialogs'
import {useItemsStore} from '@/stores/items'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import PageControlDeck from '@/components/elements/PageControlDeck.vue'
import DeckSortPicker from '@/components/elements/DeckSortPicker.vue'
import AnimatedNumber from '@/components/elements/AnimatedNumber.vue'
import Loading from '@/components/elements/Loading.vue'
import PillSlider from '@/components/ui/PillSlider.vue'
import ItemsBrowseSkeleton from '@/components/items/ItemsBrowseSkeleton.vue'
import GalleryCard from '@/components/galleries/GalleryCard.vue'
import {useResponsiveGridLayout} from '@/composable/useResponsiveGridLayout'
import {useMainScrollOverflow} from '@/composable/useMainScrollOverflow'
import {scrollMainTo} from '@/utils/mainScroll'
import {pickerOption} from '@/utils/pagePickerField'
import {typedApi} from '@/services/typedApi'
import {setNotification} from '@/services/notificationService'
import {ensureGalleriesSynced, gallerySyncChangedList} from '@/utils/gallerySync'
import DialogGallery from '@/components/galleries/DialogGallery.vue'
import DialogPickImages from '@/components/galleries/DialogPickImages.vue'
import {GALLERY_SORTS, type GalleryListItem, type GallerySort} from '@shared/galleries'

const PAGE_SIZE = 60
/** Gallery covers are portrait photos. */
const COVER_ASPECT = 3 / 4
const SIZE_STORAGE_KEY = 'mediachips:galleries-card-size'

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

function readStoredSize(): number {
  try {
    const value = Number(window.localStorage.getItem(SIZE_STORAGE_KEY))
    return Number.isFinite(value) && value >= 1 && value <= 6 ? value : 3
  } catch {
    return 3
  }
}

/** Card size (1–6) of the galleries grid, kept apart from the media/tag pages. */
const size = ref(readStoredSize())
function onSizeChange(value: number) {
  size.value = value
  try {
    window.localStorage.setItem(SIZE_STORAGE_KEY, String(value))
  } catch {
    // Storage can be unavailable in restricted browser contexts.
  }
}

const gridRef = ref<HTMLElement | null>(null)
const gridOptions = computed(() => ({size: size.value, gapSize: 'auto', imageAspectRatio: COVER_ASPECT}))
const {gridStyle} = useResponsiveGridLayout(gridRef, gridOptions)
const {mainScrollOverflowing} = useMainScrollOverflow({
  watchSources: [() => items.value.length, () => total.value],
})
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


const performerNames = (item: GalleryListItem) => {
  const names = item.tagIds.map((id) => appStore.getTagById(id)?.name).filter(Boolean) as string[]
  return names.length > 2 ? `${names.slice(0, 2).join(', ')} +${names.length - 2}` : names.join(', ')
}

const cardSubtitle = (item: GalleryListItem) => {
  const count = t('galleries.image_count', {count: item.imageCount}, item.imageCount)
  const names = item.tagIds.length ? performerNames(item) : ''
  return names ? `${count} · ${names}` : count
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

function onInfiniteIntersect(isIntersecting: boolean) {
  if (!isIntersecting || loading.value || items.value.length >= total.value) return
  void loadMore()
}

const scrollTop = () => {
  scrollMainTo({top: 0, behavior: 'smooth'})
}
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

/** Favorite toggled on a card: a favorites-only list drops the gallery, others update in place. */
function onCardChanged(gallery: GalleryListItem) {
  if (favoritesOnly.value && !gallery.favorite) {
    void reloadKeepingCount()
    return
  }
  onChanged(gallery)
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

.page-galleries__size-slider {
  width: 222px;
  flex: 0 0 auto;
}

.infinite-loader-full-height {
  text-align: center;
  padding: 12px 0 24px;
  /* The loader must not steal scroll anchoring from the card grid above. */
  overflow-anchor: none;
}

.scroll-top-after-items {
  padding: 60px 0 24px;
}
</style>
