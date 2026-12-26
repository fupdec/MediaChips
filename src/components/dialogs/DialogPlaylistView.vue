<template>
  <AppDialog
    model-value
    :title="playlist.name"
    :subtitle="loading ? undefined : countLabel"
    :icon="kind === 'smart' ? 'playlist-star' : 'playlist-play'"
    size="lg"
    flush
    :buttons="buttons"
    :loading="loading"
    @close="emit('close')"
  >
    <div class="playlist-view">
      <v-alert v-if="error" type="error" variant="tonal">{{ error }}</v-alert>
      <v-alert v-else-if="!loading && !items.length" type="info" variant="text">
        {{ kind === 'smart' ? t('playlists.smart_playlist_empty') : t('playlists.no_videos_added') }}
        <template v-if="conditions.length">
          <div v-if="conditions.length > 1" class="mt-3">
            {{ t('filters.match_prefix') }}
            {{ matchAny ? t('filters.match_any') : t('filters.match_all') }}
            {{ t('filters.match_suffix') }}
          </div>
          <FiltersChips class="mt-2" :filters="conditions" readonly/>
        </template>
      </v-alert>

      <ol v-else class="playlist-view__list">
        <li v-for="(item, index) in shown" :key="item.id">
          <button
            type="button"
            class="playlist-view__item"
            :aria-label="t('playlists.play_from', {name: itemName(item)})"
            :title="t('playlists.play_from', {name: itemName(item)})"
            @click="emit('play', items, item)"
          >
            <span class="playlist-view__position">{{ index + 1 }}</span>
            <span class="playlist-view__thumb">
              <v-img :src="thumb(item)" :aspect-ratio="16 / 9" cover/>
              <v-icon class="playlist-view__play" icon="mdi-play" size="20"/>
            </span>
            <span class="playlist-view__name">{{ itemName(item) }}</span>
          </button>
        </li>
      </ol>

      <div v-if="shown.length < items.length" class="playlist-view__more">
        <v-btn variant="tonal" @click="limit += PAGE">{{ t('galleries.load_more') }}</v-btn>
      </div>
    </div>
  </AppDialog>
</template>

<script setup lang="ts">
import {computed, onMounted, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import AppDialog from '@/components/elements/AppDialog.vue'
import FiltersChips from '@/components/elements/FiltersChips.vue'
import type {DialogHeaderButton} from '@/components/elements/dialogHeaderTypes'
import {useAppStore} from '@/stores/app'
import {getApiErrorMessage} from '@/types/vue'
import {loadPlaylistItems, loadSmartPlaylistFilter, type PlaylistKind} from '@/services/playlistItems'
import {resolveMediaThumbDisplayUrl} from '@/utils/thumbSource'
import type {PagePlaylist} from '@/types/playlists'
import type {FilterObject} from '@/types/common'
import type {MediaItem} from '@/types/stores'

/** What a playlist holds. Changing the playlist itself is the job of its edit dialog. */
const props = defineProps<{
  playlist: PagePlaylist
  kind: PlaylistKind
}>()

const emit = defineEmits<{
  close: []
  edit: []
  /** Plays the listed order; without `start` from the first file that can be played. */
  play: [items: MediaItem[], start?: MediaItem]
}>()

/** A smart playlist can match the whole library: draw it in parts. */
const PAGE = 100

const {t} = useI18n()
const appStore = useAppStore()
const items = ref<MediaItem[]>([])
const loading = ref(true)
const error = ref('')
const limit = ref(PAGE)
/** Active conditions of an empty smart playlist: they tell what would fill it. */
const conditions = ref<FilterObject[]>([])
const matchAny = ref(false)
const shown = computed(() => items.value.slice(0, limit.value))

const countLabel = computed(() => {
  const count = items.value.length
  return count === 1 ? t('playlists.one_video') : t('playlists.video_count', {count})
})

const buttons = computed((): DialogHeaderButton[] => [
  {icon: 'pencil', text: t('common.edit'), action: () => emit('edit')},
  {
    kind: 'primary',
    icon: 'play',
    text: t('common.play'),
    disabled: !items.value.length,
    action: () => emit('play', items.value),
  },
])

function itemName(item: MediaItem): string {
  return String(item.name || '').trim() || String(item.id)
}

function thumb(item: MediaItem): string | undefined {
  return resolveMediaThumbDisplayUrl(appStore.mediaPath, 'videos', item.id) ?? undefined
}

async function loadConditions() {
  try {
    const filter = await loadSmartPlaylistFilter(Number(props.playlist.id))
    matchAny.value = filter?.filtersJoin === 'or'
    conditions.value = (filter?.filters || []).filter((row) => row.active !== false && !row.removed)
  } catch (e) {
    console.error(e)
  }
}

onMounted(async () => {
  try {
    items.value = await loadPlaylistItems(props.kind, Number(props.playlist.id))
    if (props.kind === 'smart' && !items.value.length) await loadConditions()
  } catch (e) {
    console.error(e)
    error.value = getApiErrorMessage(e, t('common.error'))
  } finally {
    loading.value = false
  }
})
</script>

<style scoped>
.playlist-view {
  padding: 12px;
}

.playlist-view__list {
  margin: 0;
  padding: 0;
  list-style: none;
}

.playlist-view__item {
  display: flex;
  align-items: center;
  gap: 12px;
  width: 100%;
  padding: 6px 8px;
  border-radius: 8px;
  text-align: start;
}

.playlist-view__item:hover {
  background: rgba(var(--v-theme-on-surface), .06);
}

.playlist-view__item:focus-visible {
  outline: 2px solid rgb(var(--v-theme-primary));
  outline-offset: -2px;
}

.playlist-view__position {
  flex: 0 0 auto;
  min-width: 24px;
  color: rgba(var(--v-theme-on-surface), .6);
  font-size: .8rem;
  font-variant-numeric: tabular-nums;
  text-align: end;
}

.playlist-view__thumb {
  position: relative;
  flex: 0 0 96px;
  overflow: hidden;
  border-radius: 6px;
  background: rgba(var(--v-theme-on-surface), .06);
}

.playlist-view__play {
  position: absolute;
  inset: 0;
  width: 28px;
  height: 28px;
  margin: auto;
  border-radius: 50%;
  background: rgba(0, 0, 0, .55);
  color: #fff;
}

.playlist-view__name {
  min-width: 0;
  font-size: .9rem;
  line-height: 1.35;
  overflow-wrap: anywhere;
}

.playlist-view__more {
  display: flex;
  justify-content: center;
  padding: 12px;
}
</style>
