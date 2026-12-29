<template>
  <v-container
    ref="container"
    class="playlists-layout-container"
  >
    <!-- Its only control, "new playlist", is always in the app bar already. -->
    <PageControlDeck
      class="playlists-control-deck"
      icon="format-list-bulleted"
      :title="t('navigation.playlists')"
      :controls-to-app-bar="false"
    >
      <template v-if="playlists.length || dynamicPlaylists.length" #badges>
        <span class="items-page-header__meta">
          {{ playlists.length + dynamicPlaylists.length }}
        </span>
      </template>

      <template #controls>
        <v-btn
          :aria-label="t('playlists.add_new_playlist')"
          v-if="smAndDown"
          color="success"
          variant="flat"
          size="small"
          icon
          v-tooltip:top="t('playlists.add_new_playlist')"
          @click="dialogPlaylistAdd = true"
        >
          <v-icon size="18">mdi-playlist-plus</v-icon>
        </v-btn>
        <v-btn
          v-else
          color="success"
          variant="flat"
          size="small"
          rounded="xl"
          @click="dialogPlaylistAdd = true"
        >
          <v-icon size="18" start>mdi-playlist-plus</v-icon>
          {{ t('playlists.add_new_playlist') }}
        </v-btn>
      </template>
    </PageControlDeck>

    <section class="smart-playlists-section">
      <div class="playlists-section-title d-flex align-center justify-space-between flex-wrap ga-2 mb-3">
        <div class="d-flex align-center min-width-0">
          <v-icon size="20" start>mdi-filter-variant</v-icon>
          <span>{{ t('playlists.dynamic_playlists') }}</span>
        </div>
        <div class="d-flex align-center flex-nowrap ga-2">
          <v-btn
            :aria-label="t('playlists.smart_playlists_docs')"
            v-if="smAndDown"
            color="primary"
            variant="tonal"
            size="small"
            icon
            v-tooltip:top="t('playlists.smart_playlists_docs')"
            @click="showSmartPlaylistsDocs"
          >
            <v-icon size="18">mdi-help-circle-outline</v-icon>
          </v-btn>
          <v-btn
            v-else
            color="primary"
            variant="tonal"
            size="small"
            rounded="xl"
            @click="showSmartPlaylistsDocs"
          >
            <v-icon size="18" start>mdi-help-circle-outline</v-icon>
            {{ t('playlists.smart_playlists_docs') }}
          </v-btn>
          <v-btn
            :aria-label="t('playlists.create_smart_playlist')"
            v-if="smAndDown"
            color="success"
            variant="flat"
            size="small"
            icon
            v-tooltip:top="t('playlists.create_smart_playlist')"
            @click="dialogPlaylistMix = true"
          >
            <v-icon size="18">mdi-playlist-plus</v-icon>
          </v-btn>
          <v-btn
            v-else
            color="success"
            variant="flat"
            size="small"
            rounded="xl"
            @click="dialogPlaylistMix = true"
          >
            <v-icon size="18" start>mdi-playlist-plus</v-icon>
            {{ t('playlists.create_smart_playlist') }}
          </v-btn>
        </div>
      </div>

      <v-alert
        v-if="!is_dynamic_loading && !dynamicPlaylists.length"
        type="info"
        variant="tonal"
        density="compact"
        rounded="xl"
        class="mb-4"
        icon="mdi-information-outline"
      >
        {{ t('playlists.no_smart_playlists_hint_before') }}
        <router-link
          v-if="videoPageUrl"
          :to="videoPageUrl"
          class="smart-playlists-video-link font-weight-bold text-decoration-none"
        >
          <v-icon
            :icon="videoPageIcon"
            size="16"
            class="smart-playlists-video-link__icon"
          />
          {{ videoPageLabel }}
        </router-link>
        <span v-else class="font-weight-bold">{{ videoPageLabel }}</span>
        {{ t('playlists.no_smart_playlists_hint_after') }}
      </v-alert>

      <div
        v-if="is_dynamic_loading"
        class="playlists-grid mb-4"
      >
        <PlaylistCard
          v-for="index in dynamicCardsPerRow"
          :key="`dynamic-skeleton-card-${index}`"
          :playlist="dynamicSkeletonPlaylist"
          :loading="true"
          :show-edit="false"
        />
      </div>

      <div
        v-else-if="dynamicFeatured.length"
        class="playlists-grid mb-4"
      >
        <PlaylistCard
          v-for="playlist in dynamicFeatured"
          :key="`dynamic-card-${playlist.id}`"
          :playlist="playlist"
          :video-count="playlist.count ?? undefined"
          :thumbs-loading="!is_dynamic_thumbs_loaded"
          :playing="playingPlaylistId === playlist.id"
          :selectable="itemsStore.isSelect"
          :selected="isPlaylistSelected(playlistSelectId(playlist, 'smart'))"
          :select-id="playlistSelectId(playlist, 'smart')"
          @play="playDynamic(playlist)"
          @open="view(playlist, 'smart')"
          @edit="editDynamic(playlist)"
          @delete="confirmDeletePlaylist(playlist, 'smart')"
          @update:selected="(_, meta) => onPlaylistCardSelect(playlistSelectId(playlist, 'smart'), meta)"
        />
      </div>

      <div
        v-if="is_dynamic_loading"
        class="dynamic-playlists-list"
      >
        <DynamicPlaylistRow
          v-for="index in dynamicRowSkeletonCount"
          :key="`dynamic-skeleton-row-${index}`"
          :playlist="dynamicSkeletonPlaylist"
          skeleton
        />
      </div>

      <div
        v-else-if="dynamicList.length"
        class="dynamic-playlists-list"
      >
        <DynamicPlaylistRow
          v-for="playlist in dynamicList"
          :key="`dynamic-row-${playlist.id}`"
          :playlist="playlist"
          :thumbs-loading="!is_dynamic_thumbs_loaded"
          :playing="playingPlaylistId === playlist.id"
          :selectable="itemsStore.isSelect"
          :selected="isPlaylistSelected(playlistSelectId(playlist, 'smart'))"
          :select-id="playlistSelectId(playlist, 'smart')"
          @play="playDynamic(playlist)"
          @open="view(playlist, 'smart')"
          @edit="editDynamic(playlist)"
          @delete="confirmDeletePlaylist(playlist, 'smart')"
          @update:selected="(_, meta) => onPlaylistCardSelect(playlistSelectId(playlist, 'smart'), meta)"
        />
      </div>

      <div v-if="!is_dynamic_loading && emptyDynamic.length" class="empty-playlists">
        <button
          type="button"
          class="empty-playlists__toggle"
          :aria-expanded="emptyDynamicOpen"
          @click="showEmptyDynamic = !showEmptyDynamic"
        >
          <v-icon size="20" :icon="emptyDynamicOpen ? 'mdi-chevron-up' : 'mdi-chevron-down'" aria-hidden="true"/>
          {{ t('playlists.empty_smart_playlists', {count: emptyDynamic.length}) }}
        </button>
        <div v-if="emptyDynamicOpen" class="dynamic-playlists-list">
          <DynamicPlaylistRow
            v-for="playlist in emptyDynamic"
            :key="`dynamic-empty-${playlist.id}`"
            :playlist="playlist"
            :thumbs-loading="!is_dynamic_thumbs_loaded"
            :playing="playingPlaylistId === playlist.id"
            :selectable="itemsStore.isSelect"
            :selected="isPlaylistSelected(playlistSelectId(playlist, 'smart'))"
            :select-id="playlistSelectId(playlist, 'smart')"
            @play="playDynamic(playlist)"
            @open="view(playlist, 'smart')"
            @edit="editDynamic(playlist)"
            @delete="confirmDeletePlaylist(playlist, 'smart')"
            @update:selected="(_, meta) => onPlaylistCardSelect(playlistSelectId(playlist, 'smart'), meta)"
          />
        </div>
      </div>
    </section>

    <section class="manual-playlists-section">
      <div class="playlists-section-title d-flex align-center mb-3">
        <v-icon size="20" start>mdi-playlist-play</v-icon>
        <span>{{ t('playlists.manual_playlists') }}</span>
      </div>

    <div v-if="playlists.length == 0 && is_manual_loaded" class="layout-img">
      <v-img src="/images/no-data.svg" max-height="40vh" class="my-4" contain></v-img>
      <div class="text-h6 mb-1">{{ t('empty_states.no_items_title') }}</div>
      <div class="text--secondary">{{ t('empty_states.no_items_add_first') }}</div>
      <div class="mt-4 d-flex justify-center">
        <v-btn
          color="success"
          variant="flat"
          rounded="xl"
          size="large"
          @click="dialogPlaylistAdd = true"
        >
          <v-icon start>mdi-playlist-plus</v-icon>
          {{ t('playlists.add_new_playlist') }}
        </v-btn>
      </div>
    </div>

    <div v-else class="playlists-grid">
      <PlaylistCard
        v-for="playlist in playlists"
        :key="playlist.id"
        :playlist="playlist"
        :thumbs-loading="!is_thumbs_loaded"
        :playing="playingPlaylistId === `manual-${playlist.id}`"
        :selectable="itemsStore.isSelect"
        :selected="isPlaylistSelected(playlistSelectId(playlist, 'manual'))"
        :select-id="playlistSelectId(playlist, 'manual')"
        @play="play(playlist)"
        @open="view(playlist, 'manual')"
        @edit="edit(playlist)"
        @delete="confirmDeletePlaylist(playlist, 'manual')"
        @update:selected="(_, meta) => onPlaylistCardSelect(playlistSelectId(playlist, 'manual'), meta)"
      />
    </div>
    </section>

    <DialogPlaylistAdd
      v-if="dialogPlaylistAdd"
      @close="dialogPlaylistAdd = false"
      @add="addNewPlaylist"
      :dialog="dialogPlaylistAdd"
    />

    <DialogPlaylistMix
      v-if="dialogPlaylistMix"
      :dialog="dialogPlaylistMix"
      @close="dialogPlaylistMix = false"
      @saved="onMixSaved"
    />

    <!-- Hidden while its playlist is edited, then loaded again with the changes. -->
    <DialogPlaylistView
      v-if="viewed && viewedPlaylist && !dialogPlaylistEdit && !dialogSmartPlaylistEdit"
      :playlist="viewedPlaylist"
      :kind="viewed.kind"
      @close="viewed = null"
      @edit="editViewed"
      @play="playViewed"
    />

    <DialogPlaylistEdit
      v-if="dialogPlaylistEdit"
      @close="dialogPlaylistEdit = false"
      @delete="deletePlaylist"
      @updatePlaylist="getPlaylists"
      :dialog="dialogPlaylistEdit"
      :playlist="playlist_edit ?? undefined"
    />

    <DialogSmartPlaylistEdit
      v-if="dialogSmartPlaylistEdit"
      @close="dialogSmartPlaylistEdit = false"
      @delete="deleteSmartPlaylist"
      @updatePlaylist="onSmartPlaylistUpdated"
      :dialog="dialogSmartPlaylistEdit"
      :playlist="smart_playlist_edit ?? undefined"
    />
  </v-container>
</template>

<script setup lang="ts">
import {ref, computed, watch, onMounted, onBeforeUnmount, nextTick} from 'vue'
import {useI18n} from 'vue-i18n'
import {useDisplay} from 'vuetify'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {usePlayerStore} from '@/stores/player'
import {useSettingsStore} from '@/stores/settings'
import PageControlDeck from '@/components/elements/PageControlDeck.vue'
import {typedApi} from '@/services/typedApi'
import DialogPlaylistAdd from "@/components/dialogs/DialogPlaylistAdd.vue"
import DialogPlaylistEdit from "@/components/dialogs/DialogPlaylistEdit.vue"
import DialogSmartPlaylistEdit from "@/components/dialogs/DialogSmartPlaylistEdit.vue"
import DialogPlaylistView from "@/components/dialogs/DialogPlaylistView.vue"
import DialogPlaylistMix from "@/components/dialogs/DialogPlaylistMix.vue"
import PlaylistCard from "@/components/playlists/PlaylistCard.vue"
import DynamicPlaylistRow from "@/components/playlists/DynamicPlaylistRow.vue"
import {loadPlaylistItems, type PlaylistKind} from '@/services/playlistItems'
import {loadPlaylistThumbs} from '@/utils/playlistThumbs'
import {splitEmptyPlaylists} from '@/utils/smartPlaylists'
import {openSeparatePlayer, canOpenSeparatePlayer} from '@/utils/playerWindow'
import {setNotification} from '@/services/notificationService'
import {useEventBus} from '@/utils/eventBus'
import {useDialogsStore} from '@/stores/dialogs'
import {useAppShell} from '@/composable/appShell'
import {getErrorStatus} from '@/types/vue'
import {getDefaultMediaTypeId, getDefaultVideoType} from '@/utils/mediaType'
import {getMediaTypeName} from '@/utils/mediaTypeI18n'
import type { ParsedDynamicPlaylistSummary } from '@shared/schemas/filters'
import type { SavedFilterBasic } from '@shared/entities/filter'
import type { PagePlaylist } from '@/types/playlists'
import type { MediaItem } from '@/types/stores'

const toPagePlaylistFromBasic = (playlist: SavedFilterBasic): PagePlaylist => ({
  id: playlist.id,
  name: playlist.name ?? '',
  count: null,
  countLoading: true,
  previewIds: [],
  thumbs: [],
})

const toPagePlaylistFromSummary = (playlist: ParsedDynamicPlaylistSummary): PagePlaylist => ({
  id: playlist.id,
  name: playlist.name ?? '',
  count: Number(playlist.count) || 0,
  countLoading: false,
  previewIds: playlist.previewIds || [],
  thumbs: [],
})
const appStore = useAppStore()
const itemsStore = useItemsStore()
const dialogsStore = useDialogsStore()
const playerStore = usePlayerStore()
const settingsStore = useSettingsStore()
const {t} = useI18n()
const {width, smAndDown} = useDisplay()
const appShell = useAppShell()


const container = ref<HTMLElement | null>(null)
const playlists = ref<PagePlaylist[]>([])
const dynamicPlaylists = ref<PagePlaylist[]>([])
const is_thumbs_loaded = ref(false)
const is_manual_loaded = ref(false)
const is_dynamic_loading = ref(false)
const is_dynamic_thumbs_loaded = ref(false)
const playingPlaylistId = ref<string | number | null>(null)
const dialogPlaylistEdit = ref(false)
const dialogSmartPlaylistEdit = ref(false)
const dialogPlaylistAdd = ref(false)
const dialogPlaylistMix = ref(false)
const playlist_edit = ref<PagePlaylist | null>(null)
const smart_playlist_edit = ref<PagePlaylist | null>(null)
const eventBus = useEventBus()
const viewed = ref<{id: number; kind: PlaylistKind} | null>(null)
const viewedPlaylist = computed(() => {
  const list = viewed.value?.kind === 'smart' ? dynamicPlaylists.value : playlists.value
  return list.find((playlist) => playlist.id === viewed.value?.id) ?? null
})

/** Smart playlists use negative ids so they never collide with manual playlist ids. */
function playlistSelectId(playlist: PagePlaylist, kind: 'manual' | 'smart') {
  const id = Number(playlist.id)
  if (!Number.isFinite(id) || id <= 0) return 0
  return kind === 'smart' ? -id : id
}

function syncPlaylistsItemsStore() {
  const entities = [
    ...dynamicPlaylists.value
      .map((playlist) => ({
        id: playlistSelectId(playlist, 'smart'),
        name: playlist.name || '',
      }))
      .filter((item) => item.id !== 0),
    ...playlists.value
      .map((playlist) => ({
        id: playlistSelectId(playlist, 'manual'),
        name: playlist.name || '',
      }))
      .filter((item) => item.id !== 0),
  ]
  itemsStore.type = 'playlist'
  itemsStore.entities = entities as typeof itemsStore.entities
  itemsStore.itemsOnPage = entities as typeof itemsStore.itemsOnPage
  itemsStore.totalFiltered = entities.length
}

function isPlaylistSelected(id: number) {
  return itemsStore.isSelect && itemsStore.selectedIds.has(id)
}

function onPlaylistCardSelect(id: number, meta?: {shiftKey?: boolean}) {
  if (!id) return
  itemsStore.toggleSelect(
    meta?.shiftKey ? ({shiftKey: true} as MouseEvent) : null,
    {id},
  )
}

watch(
  [playlists, dynamicPlaylists],
  () => {
    if (itemsStore.type === 'playlist') syncPlaylistsItemsStore()
  },
  {deep: true},
)

const apiUrl = computed(() => appStore.localhost)

const videoMediaType = computed(() => getDefaultVideoType(appStore.mediaTypes) ?? null)

const videoPageUrl = computed(() => {
  const mediaTypeId = videoMediaType.value?.id ?? getDefaultMediaTypeId(appStore.mediaTypes)
  return mediaTypeId ? `/media?mediaTypeId=${mediaTypeId}` : null
})

const videoPageLabel = computed(() => {
  if (videoMediaType.value) return getMediaTypeName(videoMediaType.value, t)
  return t('playlists.no_smart_playlists_video_page')
})

const videoPageIcon = computed(() => {
  const icon = videoMediaType.value?.icon
  return icon ? `mdi-${icon}` : 'mdi-video'
})

const dynamicCardsPerRow = computed(() => {
  if (width.value >= 1900) return 5
  if (width.value >= 1500) return 4
  if (width.value >= 1200) return 3
  if (width.value >= 900) return 2
  return 1
})

const splitDynamic = computed(() => splitEmptyPlaylists(dynamicPlaylists.value))
const dynamicFeatured = computed(() => splitDynamic.value.filled.slice(0, dynamicCardsPerRow.value))
const dynamicList = computed(() => splitDynamic.value.filled.slice(dynamicCardsPerRow.value))
const emptyDynamic = computed(() => splitDynamic.value.empty)
const showEmptyDynamic = ref(false)
// "Select all" takes the empty ones too: never leave a selected playlist out of sight.
const emptyDynamicOpen = computed(() => showEmptyDynamic.value || itemsStore.isSelect)
const dynamicRowSkeletonCount = 4
const dynamicSkeletonPlaylist: PagePlaylist = { id: 0, name: '', thumbs: [], count: 0 }

const enrichMediaItem = (item: MediaItem): MediaItem & { key: string } => ({
  ...item,
  tags: item.tags || [],
  values: item.values || [],
  key: String(item.id),
})

const playVideos = async (videos: MediaItem[]) => {
  if (!videos?.length) return false

  return itemsStore.playVideo({
    video: videos[0],
    videos,
    trustPath: true,
  })
}

const applyFullPlaylist = async (videos: MediaItem[]) => {
  const firstPlayable = await itemsStore.findFirstPlayableVideo(videos)
    || videos.find((item) => item?.path)
    || videos[0]

  if (!firstPlayable) return false

  const useSeparatePlayer = settingsStore.open_player_in_separate_window == '1'
    && canOpenSeparatePlayer()

  if (playerStore.active) {
    playerStore.setPlaylistItems(videos, {host: apiUrl.value})

    const currentVideo = playerStore.playlist[playerStore.nowPlaying]
    const shouldRestart = playerStore.playbackError
      || !playerStore.is_file_exists
      || currentVideo?.id !== firstPlayable.id

    if (shouldRestart) {
      await itemsStore.playVideo({
        video: firstPlayable,
        videos,
        trustPath: true,
      })
    }

    return true
  }

  if (useSeparatePlayer) {
    if (openSeparatePlayer({
      video: firstPlayable,
      videos,
      time: 0,
    })) {
      return true
    }
  }

  return false
}

const play = async (playlist: PagePlaylist) => {
  if (playingPlaylistId.value) return

  playingPlaylistId.value = `manual-${playlist.id}`
  let started = false

  try {
    const firstId = playlist.previewIds?.[0]
    if (firstId) {
      try {
        const basicsRes = await typedApi.getMediaBasics({
          ids: [firstId],
        })
        const firstVideo = basicsRes.data?.items?.[0]
        if (firstVideo) {
          started = await playVideos([enrichMediaItem(firstVideo)])
        }
      } catch (e) {
        console.log('Quick play failed, loading full playlist:', e)
      }
    }

    const videos = await loadPlaylistItems('manual', playlist.id)

    const videoCount = videos.length
    if (playlist.count !== videoCount) {
      playlist.count = videoCount
    }

    if (!videos.length) {
      if (!started) {
        setNotification({
          type: 'error',
          title: t('playlists.no_videos_added'),
        })
      }
      return
    }

    if (started) {
      if (await applyFullPlaylist(videos)) return
    }

    const played = await playVideos(videos)
    if (!played && !started) {
      setNotification({
        type: 'error',
        title: t('playlists.preparing_playback_failed'),
      })
    }
  } catch (e) {
    console.log('Error loading playlist videos:', e)
    setNotification({
      type: 'error',
      title: t('playlists.preparing_playback_failed'),
    })
  } finally {
    playingPlaylistId.value = null
  }
}

const playDynamic = async (playlist: PagePlaylist) => {
  if (playingPlaylistId.value) return

  playingPlaylistId.value = playlist.id
  let started = false

  try {
    const firstId = playlist.previewIds?.[0]

    if (firstId) {
      try {
        const basicsRes = await typedApi.getMediaBasics({
          ids: [firstId],
        })
        const firstVideo = basicsRes.data?.items?.[0]

        if (firstVideo) {
          started = await playVideos([enrichMediaItem(firstVideo)])
        }
      } catch (e) {
        console.log('Quick play failed, loading full playlist:', e)
      }
    }

    const res = await typedApi.getSavedFilterMedia(playlist.id, {mode: 'play'})
    const videos = (res.data?.items || []).map(enrichMediaItem)
    const videoCount = Number(res.data?.count ?? videos.length) || videos.length

    if (!videos.length) {
      if (!started) {
        setNotification({
          type: 'error',
          title: t('playlists.no_videos_added'),
        })
      }
      return
    }

    if (playlist.count !== videoCount) {
      playlist.count = videoCount
      const stored = dynamicPlaylists.value.find((item) => item.id === playlist.id)
      if (stored) stored.count = videoCount
    }

    if (started) {
      if (await applyFullPlaylist(videos)) return
    }

    const played = await playVideos(videos)

    if (!played && !started) {
      setNotification({
        type: 'error',
        title: t('playlists.preparing_playback_failed'),
      })
    }
  } catch (e) {
    console.log('Error loading dynamic playlist videos:', e)
    setNotification({
      type: 'error',
      title: t('playlists.preparing_playback_failed'),
    })
  } finally {
    playingPlaylistId.value = null
  }
}

const applyDynamicSummaryMap = (
  summaries: Map<number, {count?: number; previewIds?: number[]}>,
) => {
  for (const playlist of dynamicPlaylists.value) {
    const match = summaries.get(Number(playlist.id))
    playlist.count = Number(match?.count) || 0
    playlist.previewIds = match?.previewIds || []
    playlist.countLoading = false
  }
}

const loadDynamicPlaylistSummaries = async () => {
  if (!dynamicPlaylists.value.length) {
    is_dynamic_thumbs_loaded.value = true
    return
  }

  // Prefer one aggregate request (server-cached) over per-playlist summary fan-out.
  try {
    const res = await typedApi.getDynamicPlaylists()
    applyDynamicSummaryMap(new Map(
      (res.data || []).map((item) => [Number(item.id), {
        count: item.count == null ? undefined : Number(item.count),
        previewIds: item.previewIds,
      }]),
    ))
  } catch (aggregateError) {
    console.log('Error loading dynamic playlist summaries; falling back per id:', aggregateError)

    await Promise.all(dynamicPlaylists.value.map(async (playlist) => {
      try {
        const res = await typedApi.getSavedFilterSummary(playlist.id)
        playlist.count = Number(res.data?.count) || 0
        playlist.previewIds = res.data?.previewIds || []
      } catch (e) {
        console.log(`Error loading summary for playlist ${playlist.id}:`, e)
        playlist.count = 0
        playlist.previewIds = []
      } finally {
        playlist.countLoading = false
      }
    }))
  }

  try {
    await loadPlaylistThumbs(dynamicPlaylists.value, { mediaPath: appStore.mediaPath })
  } catch (e) {
    console.log('Error loading dynamic playlist thumbs:', e)
  } finally {
    is_dynamic_thumbs_loaded.value = true
  }
}

const loadDynamicPlaylists = async () => {
  is_dynamic_loading.value = true
  is_dynamic_thumbs_loaded.value = false

  try {
    const res = await typedApi.getDynamicPlaylistsBasic()
    dynamicPlaylists.value = (res.data || []).map(toPagePlaylistFromBasic)
  } catch (e: unknown) {
    if (getErrorStatus(e) === 404) {
      try {
        const res = await typedApi.getDynamicPlaylists()
        dynamicPlaylists.value = (res.data || []).map(toPagePlaylistFromSummary)
        is_dynamic_loading.value = false
        if (!dynamicPlaylists.value.length) {
          is_dynamic_thumbs_loaded.value = true
          return
        }
        try {
          await loadPlaylistThumbs(dynamicPlaylists.value, { mediaPath: appStore.mediaPath })
        } catch (thumbError) {
          console.log('Error loading dynamic playlist thumbs:', thumbError)
        } finally {
          is_dynamic_thumbs_loaded.value = true
        }
        return
      } catch (fallbackError) {
        console.log('Error loading dynamic playlists (fallback):', fallbackError)
      }
    }
    console.log('Error loading dynamic playlists:', e)
    dynamicPlaylists.value = []
  } finally {
    is_dynamic_loading.value = false
  }

  void loadDynamicPlaylistSummaries()
}

const getPlaylists = async () => {
  is_manual_loaded.value = false
  is_thumbs_loaded.value = false

  try {
    const res = await typedApi.getPlaylistSummary()
    playlists.value = (res.data || []).map((playlist) => ({
      ...playlist,
      name: playlist.name ?? '',
      thumbs: [],
    }))
    is_manual_loaded.value = true
    is_thumbs_loaded.value = true
    loadPlaylistThumbs(playlists.value, { mediaPath: appStore.mediaPath })
  } catch (e) {
    console.log('Error loading playlists:', e)
    playlists.value = []
    is_manual_loaded.value = true
    is_thumbs_loaded.value = true
  }
}

const loadAllPlaylists = async () => {
  await getPlaylists()
  loadDynamicPlaylists()
}

const deletePlaylist = async () => {
  viewed.value = null
  dialogPlaylistEdit.value = false

  if (!playlist_edit.value?.id) return

  try {
    await typedApi.deletePlaylist(playlist_edit.value.id)
  } catch (e) {
    console.log(e)
  }

  await getPlaylists()
}

function confirmDeletePlaylist(playlist: PagePlaylist, kind: 'manual' | 'smart') {
  const selectId = playlistSelectId(playlist, kind)
  if (!selectId) return
  dialogsStore.confirm.checkBox = false
  dialogsStore.confirm.checkBox2 = false
  dialogsStore.confirm.checkBox2RequiresPrimary = false
  dialogsStore.confirm.checkBoxText = t('actions.delete_permanently')
  dialogsStore.confirm.checkBox2Text = ''
  dialogsStore.confirm.text = kind === 'smart'
    ? t('playlists.delete_smart_playlist_confirm')
    : t('playlists.delete_confirm')
  dialogsStore.confirm.permanentText = t('playlists.delete_permanently_confirm')
  dialogsStore.confirm.action = async () => {
    const permanent = Boolean(dialogsStore.confirm.checkBox)
    try {
      if (kind === 'smart') {
        await typedApi.deleteSavedFilter(playlist.id, {permanent})
        await loadDynamicPlaylists()
      } else {
        await typedApi.deletePlaylist(playlist.id, {permanent})
        await getPlaylists()
      }
      itemsStore.selection = itemsStore.selection.filter((id) => Number(id) !== selectId)
      setNotification({
        type: 'success',
        title: t('playlists.delete_selected_done', {count: 1}),
      })
    } catch (error) {
      console.warn('Failed deleting playlist', playlist.id, error)
      setNotification({
        type: 'warning',
        title: t('playlists.delete_selected_failed'),
      })
    }
  }
  dialogsStore.confirm.show = true
}

const addNewPlaylist = async () => {
  dialogPlaylistAdd.value = false
  await getPlaylists()
}

function view(playlist: PagePlaylist, kind: PlaylistKind) {
  viewed.value = {id: playlist.id, kind}
}

function editViewed() {
  const playlist = viewedPlaylist.value
  if (!playlist) return
  if (viewed.value?.kind === 'smart') editDynamic(playlist)
  else edit(playlist)
}

async function playViewed(items: MediaItem[], start?: MediaItem) {
  viewed.value = null
  try {
    const video = start || await itemsStore.findFirstPlayableVideo(items) || items[0]
    if (await itemsStore.playVideo({video, videos: items, trustPath: true})) return
  } catch (error) {
    console.error(error)
  }
  setNotification({type: 'error', title: t('playlists.preparing_playback_failed')})
}

const edit = (playlist: PagePlaylist) => {
  playlist_edit.value = playlist
  dialogPlaylistEdit.value = true
}

const editDynamic = (playlist: PagePlaylist) => {
  smart_playlist_edit.value = playlist
  dialogSmartPlaylistEdit.value = true
}

const onSmartPlaylistUpdated = async () => {
  const playlistId = smart_playlist_edit.value?.id
  await loadDynamicPlaylists()
  if (playlistId) {
    const updated = dynamicPlaylists.value.find((item) => item.id === playlistId)
    if (updated) smart_playlist_edit.value = updated
  }
}

const deleteSmartPlaylist = async () => {
  viewed.value = null
  dialogSmartPlaylistEdit.value = false

  if (!smart_playlist_edit.value?.id) return

  try {
    const savedFilter = smart_playlist_edit.value
    await typedApi.deleteSavedFilter(savedFilter.id)
  } catch (e) {
    console.log(e)
  }

  smart_playlist_edit.value = null
  await loadDynamicPlaylists()
}

const showSmartPlaylistsDocs = () => {
  appShell.showDocumentation('playlists.smart')
}

async function onPlaylistsReload() {
  await loadAllPlaylists()
  syncPlaylistsItemsStore()
}

async function onMixSaved(kind: 'smart' | 'static') {
  if (kind === 'smart') {
    await loadDynamicPlaylists()
  } else {
    await getPlaylists()
  }
  syncPlaylistsItemsStore()
}

onMounted(async () => {
  syncPlaylistsItemsStore()
  eventBus.on('playlists:reload', onPlaylistsReload)
  await nextTick()
  await loadAllPlaylists()
  syncPlaylistsItemsStore()
})

onBeforeUnmount(() => {
  eventBus.off('playlists:reload', onPlaylistsReload)
  if (itemsStore.type === 'playlist') {
    itemsStore.clearSelection()
    itemsStore.type = ''
    itemsStore.entities = []
    itemsStore.itemsOnPage = []
    itemsStore.totalFiltered = 0
  }
})
</script>

<style lang="scss" scoped>
.playlists-layout-container.v-container {
  padding-top: 16px;
}

.playlists-grid {
  display: grid;
  gap: 20px 16px;
  grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
}

.dynamic-playlists-list {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.empty-playlists {
  margin-top: 8px;
}

.empty-playlists__toggle {
  display: flex;
  align-items: center;
  gap: 6px;
  min-height: 44px;
  padding: 0 8px;
  border-radius: 8px;
  color: rgba(var(--v-theme-on-surface), .7);
  font-size: .9rem;

  &:hover {
    background: rgba(var(--v-theme-on-surface), .06);
  }

  &:focus-visible {
    outline: 2px solid rgb(var(--v-theme-primary));
  }
}

.playlists-section-title {
  font-size: 1rem;
  font-weight: 600;
  line-height: 1.3;
}

.smart-playlists-section {
  margin-bottom: 32px;
}

.manual-playlists-section {
  margin-bottom: 24px;
}

.smart-playlists-video-link {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  color: inherit;

  &:hover,
  &:visited,
  &:active {
    color: inherit;
  }

  &__icon {
    color: inherit;
  }
}
</style>
