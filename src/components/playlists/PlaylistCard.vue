<template>
  <v-card
    class="playlist-card item"
    :class="{
      'playlist-card--selected': selected,
      'item--selecting': selectable && !loading,
    }"
    rounded="lg"
    elevation="2"
    @contextmenu.stop="showContextMenu"
  >
    <div
      class="playlist-cover"
      :class="{
        'playlist-cover--playing': playing,
        'playlist-cover--thumbs-loading': thumbsLoading && !loading,
      }"
      @click="onCoverClick"
      v-ripple="loading ? false : { class: 'text-primary' }"
    >
      <div v-if="loading" class="playlist-cover__state">
        <v-skeleton-loader type="image" class="playlist-cover__skeleton"/>
      </div>

      <div v-else-if="thumbsLoading" class="playlist-cover__state">
        <v-skeleton-loader type="image" class="playlist-cover__skeleton"/>
      </div>

      <div v-else-if="displayThumbs.length === 0" class="playlist-cover__state playlist-cover__empty">
        <v-icon size="52" color="grey-darken-1">mdi-playlist-play</v-icon>
      </div>

      <PlaylistCollage
        v-else
        :thumbs="displayThumbs"
      />

      <div
        class="playlist-cover__overlay"
        :class="{'playlist-cover__overlay--visible': playing || thumbsLoading}"
      >
        <v-progress-circular
          v-if="playing"
          indeterminate
          color="white"
          size="42"
          width="3"
        />
        <v-btn
          v-else
          icon
          color="white"
          variant="flat"
          size="large"
          class="play-btn"
          :aria-label="t('common.play')"
        >
          <v-icon size="30">mdi-play</v-icon>
        </v-btn>
      </div>
    </div>

    <div
      v-if="loading"
      class="playlist-card__footer playlist-card__footer--loading"
    >
      <v-skeleton-loader type="text@2" width="70%"/>
    </div>

    <div
      v-else
      class="playlist-card__footer"
      role="button"
      tabindex="0"
      @click="onFooterClick"
      @keydown.enter.self="onFooterClick"
      @keydown.space.self.prevent="onFooterClick"
      v-ripple="{ class: 'text-primary' }"
    >
      <div class="playlist-card__info">
        <div class="playlist-card__title" :title="playlist.name">
          {{ playlist.name }}
        </div>
        <div class="playlist-card__meta">
          {{ videoCountLabel }}
        </div>
      </div>

      <v-btn
        v-if="showEdit"
        icon
        variant="text"
        size="small"
        class="playlist-card__edit"
        :aria-label="t('common.edit')"
        @click.stop="emit('edit')"
      >
        <v-icon>mdi-pencil-outline</v-icon>
      </v-btn>
    </div>

    <div
      v-if="selectable && !loading"
      class="item-select-overlay"
      :class="{'item-select-overlay--selected': selected}"
      @click.stop="onSelectClick"
      @contextmenu.stop="showContextMenu"
    >
      <button
        type="button"
        class="item-select-btn"
        :class="{'item-select-btn--on': selected}"
        :aria-pressed="selected"
        :aria-label="selected ? t('appbar.buttons.unselect') : t('appbar.buttons.select')"
        tabindex="-1"
      >
        <v-icon
          size="18"
          v-if="selected"
          icon="mdi-check"
        />
      </button>
    </div>
  </v-card>
</template>

<script setup lang="ts">
import {computed} from 'vue'
import {useI18n} from 'vue-i18n'
import {useItemsStore} from '@/stores/items'
import {useContextMenu} from '@/stores/contextMenu'
import PlaylistCollage from '@/components/playlists/PlaylistCollage.vue'
import type { PagePlaylist } from '@/types/playlists'
import type { ContextMenuEntry } from '@/types/stores'

const props = withDefaults(defineProps<{
  playlist: PagePlaylist
  loading?: boolean
  thumbsLoading?: boolean
  playing?: boolean
  videoCount?: number | null
  showEdit?: boolean
  selectable?: boolean
  selected?: boolean
  /** Encoded selection id (manual positive / smart negative). */
  selectId?: number | null
}>(), {
  loading: false,
  thumbsLoading: false,
  playing: false,
  videoCount: null,
  showEdit: true,
  selectable: false,
  selected: false,
  selectId: null,
})

const emit = defineEmits<{
  play: []
  /** Show what the playlist holds. */
  open: []
  edit: []
  delete: []
  'update:selected': [value: boolean, meta?: {shiftKey?: boolean}]
}>()
const {t} = useI18n()
const itemsStore = useItemsStore()
const contextMenuStore = useContextMenu()

function onSelectClick(event: MouseEvent) {
  emit('update:selected', !props.selected, {shiftKey: event.shiftKey})
}

function onCoverClick(event: MouseEvent) {
  if (props.loading) return
  if (props.selectable) {
    emit('update:selected', !props.selected, {shiftKey: event.shiftKey})
    return
  }
  emit('play')
}

function onFooterClick(event: MouseEvent | KeyboardEvent) {
  if (props.selectable) {
    emit('update:selected', !props.selected, {shiftKey: event.shiftKey})
    return
  }
  emit('open')
}

function selectPlaylist(event?: MouseEvent | null) {
  const id = Number(props.selectId)
  if (Number.isFinite(id) && id !== 0 && itemsStore.type === 'playlist') {
    itemsStore.toggleSelect(event ?? null, {id})
    return
  }
  emit('update:selected', !props.selected, {shiftKey: Boolean(event?.shiftKey)})
}

function showContextMenu(event: MouseEvent) {
  if (props.loading) return
  event.preventDefault()
  const id = Number(props.selectId)
  const isSelected = props.selected
    || (Number.isFinite(id) && id !== 0 && itemsStore.selectedIds.has(id))
  const content: ContextMenuEntry[] = [
    {
      name: t('common.play'),
      type: 'item',
      icon: 'play',
      action: () => emit('play'),
    },
    {
      name: t('documentation.open'),
      type: 'item',
      icon: 'playlist-play',
      action: () => emit('open'),
    },
    {
      name: t('common.edit'),
      type: 'item',
      icon: 'pencil',
      action: () => emit('edit'),
    },
    {
      name: isSelected ? t('appbar.buttons.unselect') : t('appbar.buttons.select'),
      type: 'item',
      icon: isSelected ? 'checkbox-blank-outline' : 'checkbox-marked-outline',
      action: (ev?: unknown) => selectPlaylist(ev as MouseEvent),
    },
    {type: 'divider'},
    {
      name: t('common.delete'),
      type: 'item',
      icon: 'delete',
      color: 'red',
      action: () => emit('delete'),
    },
  ]
  contextMenuStore.showContextMenu({
    content,
    x: event.clientX,
    y: event.clientY,
    targetItemId: Number.isFinite(id) ? id : Number(props.playlist.id),
  })
}

const displayThumbs = computed(() => (props.playlist.thumbs || []).slice(0, 4))

const videoCount = computed(() => {
  if (props.playlist.countLoading) return null
  if (props.videoCount != null) return Number(props.videoCount) || 0
  if (props.playlist.count != null) return Number(props.playlist.count) || 0
  return props.playlist.media?.length || 0
})

const videoCountLabel = computed(() => {
  if (videoCount.value == null) return t('playlists.count_loading')
  const count = videoCount.value
  if (count === 0) return t('playlists.no_videos_added')
  if (count === 1) return t('playlists.one_video')
  return t('playlists.video_count', {count})
})

</script>

<style lang="scss" scoped>
.playlist-card {
  position: relative;
  overflow: hidden;
  transition: box-shadow 0.2s ease;

  &:hover {
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.28);

    .playlist-cover__overlay {
      opacity: 1;
    }

    .playlist-card__edit {
      opacity: 1;
    }
  }
}

.playlist-cover {
  position: relative;
  isolation: isolate;
  aspect-ratio: 16 / 9;
  background: linear-gradient(145deg, #1f1f1f 0%, #121212 100%);
  cursor: pointer;
  overflow: hidden;
}

.playlist-cover__state {
  width: 100%;
  height: 100%;
}

.playlist-cover__skeleton {
  width: 100%;
  height: 100%;
}

.playlist-cover__empty {
  display: flex;
  align-items: center;
  justify-content: center;
}

.playlist-cover__overlay {
  position: absolute;
  // Collage images use z-index: 1, so controls must sit above them.
  z-index: 2;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  background: rgba(0, 0, 0, 0.42);
  opacity: 0;
  transition: opacity 0.2s ease;
  pointer-events: none;
}

.playlist-cover__overlay--visible {
  opacity: 1;
}

// Without hover the play button is always there, so the cover and the title do not look like one action.
@media (hover: none) {
  .playlist-cover__overlay {
    background: none;
    opacity: 1;
  }
}

.playlist-card__footer:focus-visible {
  outline: 2px solid rgb(var(--v-theme-primary));
  outline-offset: -2px;
}

.playlist-cover--thumbs-loading:hover .playlist-cover__overlay,
.playlist-cover--playing .playlist-cover__overlay {
  opacity: 1;
}

.play-btn {
  box-shadow: 0 4px 16px rgba(0, 0, 0, 0.35);
}

.playlist-card__footer {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 12px 10px 12px 14px;
  cursor: pointer;
  min-height: 68px;
}

.playlist-card__footer--loading {
  cursor: default;
}

.playlist-card__info {
  min-width: 0;
  flex: 1;
}

.playlist-card__title {
  font-size: 0.98rem;
  font-weight: 600;
  line-height: 1.3;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.playlist-card__meta {
  margin-top: 2px;
  font-size: 0.78rem;
  opacity: 0.7;
}

.playlist-card__edit {
  opacity: 0.55;
  transition: opacity 0.2s ease;
}
</style>
