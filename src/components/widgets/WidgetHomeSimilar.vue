<template>
  <section class="widget-home-similar mb-6">
    <div class="d-flex align-center justify-space-between mb-3">
      <div class="d-flex align-center text-h6">
        <v-icon class="mr-2" size="24">mdi-creation-outline</v-icon>
        <span>{{ t('home.widgets.similar') }}</span>
      </div>

      <div class="d-flex align-center ga-1">
        <v-btn
          v-if="seedItem || items.length"
          v-tooltip:top="t('home.widgets.reshuffle')"
          @click="reshuffle"
          :loading="loading"
          color="primary"
          icon
          size="small"
          variant="text"
          :aria-label="t('home.widgets.reshuffle')"
        >
          <v-icon>mdi-shuffle</v-icon>
        </v-btn>

        <v-btn
          v-if="items.length"
          @click="onViewAll"
          color="primary"
          variant="text"
          rounded
          size="small"
        >
          {{ t('home.widgets.view_all') }}
          <v-icon end size="18">mdi-chevron-right</v-icon>
        </v-btn>
      </div>
    </div>

    <div
      v-if="seedItem || items.length"
      class="widget-home-similar__scroll"
    >
      <template v-if="seedItem">
        <WidgetMediaCard
          :item="seedItem"
          :thumb="seedItem.thumb"
          :badge="t('home.widgets.similar_seed_badge')"
          variant="views"
          @click="onOpen(seedItem)"
        />
        <div
          class="widget-home-similar__divider"
          aria-hidden="true"
        >
          <v-icon size="18" color="primary">mdi-approximately-equal</v-icon>
        </div>
      </template>

      <WidgetMediaCard
        v-for="item in items"
        :key="item.id"
        :item="item"
        :thumb="item.thumb"
        variant="views"
        @click="onOpen(item)"
      />
    </div>

    <div
      v-else-if="loading"
      class="widget-home-similar__scroll"
      aria-hidden="true"
    >
      <HomeCardSkeleton
        v-for="index in 5"
        :key="index"
        variant="media"
        :seed="index === 1"
      />
    </div>

    <div
      v-else
      class="widget-home-similar__empty text-medium-emphasis text-caption"
    >
      <div>{{ t('home.widgets.similar_empty') }}</div>
      <v-btn
        class="mt-2"
        size="small"
        color="primary"
        variant="tonal"
        rounded="xl"
        prepend-icon="mdi-auto-fix"
        @click="openPrepareSimilar"
      >
        {{ t('empty_states.prepare_library') }}
      </v-btn>
    </div>
  </section>
</template>

<script setup lang="ts">
import {onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useRouter} from 'vue-router'
import {typedApi} from '@/services/typedApi'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {useOpenMediaList} from '@/utils/openMediaList'
import {openLibrarySetupWizardQuery} from '@/composable/useLibrarySetupWizard'
import {loadHomeMediaThumbs} from '@/utils/homeMediaThumbs'
import {resolveOpenMediaKind} from '@/utils/openMediaKind'
import {openTextMedia} from '@/utils/openTextMedia'
import {openComic} from '@/utils/openComic'
import {findMediaTypeById} from '@/utils/mediaType'
import WidgetMediaCard from '@/components/widgets/WidgetMediaCard.vue'
import HomeCardSkeleton from '@/components/widgets/HomeCardSkeleton.vue'
import type {HomeMediaItem} from '@/types/widgets'
import type {ParsedHomeSimilarResponse} from '@shared/schemas/home'

const props = withDefaults(defineProps<{
  limit?: number
}>(), {
  limit: 12,
})

const {t} = useI18n()
const router = useRouter()
const appStore = useAppStore()
const itemsStore = useItemsStore()
const {openMediaList} = useOpenMediaList()

const loading = ref(true)
const payload = ref<ParsedHomeSimilarResponse>({seed: null, seedItem: null, items: []})
const seedItem = ref<HomeMediaItem | null>(null)
const items = ref<HomeMediaItem[]>([])

async function loadSimilar(excludeSeedId?: number | null) {
  loading.value = true
  try {
    const res = await typedApi.getHomeSimilar({
      limit: props.limit,
      ...(excludeSeedId && excludeSeedId > 0 ? {excludeSeedId} : {}),
    })
    payload.value = res.data
    const nextSeed = (res.data.seedItem || null) as HomeMediaItem | null
    const nextItems = (res.data.items || []) as HomeMediaItem[]
    const withThumbs = [nextSeed, ...nextItems].filter(Boolean) as HomeMediaItem[]
    await loadHomeMediaThumbs(withThumbs, appStore.mediaTypes, appStore.mediaPath)
    seedItem.value = nextSeed
    items.value = nextItems
  } catch (error) {
    console.error(error)
    payload.value = {seed: null, seedItem: null, items: []}
    seedItem.value = null
    items.value = []
  } finally {
    loading.value = false
  }
}

async function onOpen(item: HomeMediaItem) {
  const mediaType = findMediaTypeById(appStore.mediaTypes, item.mediaTypeId)
  const kind = resolveOpenMediaKind(mediaType, {path: item.path})
  const queue = [
    ...(seedItem.value ? [seedItem.value] : []),
    ...items.value,
  ]

  if (kind === 'play-av') {
    await itemsStore.playVideo({
      video: item,
      videos: queue.length ? queue : [item],
    })
    return
  }
  if (kind === 'view-image') {
    itemsStore.viewImage({image: item})
    return
  }
  if (kind === 'preview-text' || kind === 'open-path') {
    openTextMedia(item, {forceExternal: kind === 'open-path'})
    return
  }
  if (kind === 'read-comic') {
    openComic(item)
    return
  }
  await openMediaList({mediaTypeId: item.mediaTypeId})
}

function onViewAll() {
  const seed = payload.value.seed
  const ids = [
    ...(seedItem.value ? [Number(seedItem.value.id)] : []),
    ...items.value.map((item) => Number(item.id)),
  ].filter((id) => id > 0)
  if (!ids.length) return
  const seedName = String(seed?.name || seed?.basename || seedItem.value?.name || '').trim()
  void openMediaList({
    mediaTypeId: seed?.mediaTypeId != null
      ? Number(seed.mediaTypeId)
      : seedItem.value?.mediaTypeId,
    ids,
    scope: {
      kind: 'similar',
      label: seedName
        ? t('home.widgets.similar_to', {name: seedName})
        : t('filters.similar_scope'),
    },
  })
}

function reshuffle() {
  const currentId = Number(seedItem.value?.id)
  void loadSimilar(Number.isFinite(currentId) && currentId > 0 ? currentId : null)
}

function openPrepareSimilar() {
  void router.push({
    path: '/settings',
    query: openLibrarySetupWizardQuery('search'),
  })
}

watch(() => props.limit, () => {
  void loadSimilar()
})

onMounted(() => {
  void loadSimilar()
})
</script>

<style lang="scss" scoped>
.widget-home-similar {
  &__scroll {
    display: flex;
    align-items: stretch;
    gap: 12px;
    overflow-x: auto;
    overflow-y: hidden;
    padding-bottom: 2px;
    scroll-snap-type: x proximity;
    -webkit-overflow-scrolling: touch;

    & > * {
      scroll-snap-align: start;
    }
  }

  &__divider {
    flex: 0 0 auto;
    align-self: center;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    opacity: 0.7;
  }

  &__empty {
    padding: 8px 2px 4px;
  }
}
</style>
