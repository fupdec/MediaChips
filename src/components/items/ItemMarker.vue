<template>
  <div
    ref="rootRef"
    class="item"
    :class="{
      'item--plain-card': plainCard,
      'big-preview': bigPreview,
      'item--selected': selected,
      'item--selecting': selectable && canSelect,
    }"
    @contextmenu.stop="showContextMenu"
  >
    <v-card
      class="item-mark"
      :class="[{ 'no-file': !isFileExists }]"
      :variant="plainCard ? 'outlined' : undefined"
      :elevation="plainCard ? 0 : undefined"
      :rounded="plainCard ? 'lg' : undefined"
      @click="onCardClick"
    >
      <div class="item-mark__preview">
        <ItemPreviewVideo
          v-if="videoMedia"
          :media="videoMedia"
          :is-file-exists="isFileExists"
          preview-host="compact"
          v-bind="thumb ? { thumbUrl: thumb } : {}"
          :preview-start-time="markTime"
          :preview-end-time="markEnd"
          :play-time="markTime"
          @update-big-preview="bigPreview = $event"
        />

        <v-sheet
          v-if="clipDurationLabel"
          class="item-mark__duration"
        >{{ clipDurationLabel }}
        </v-sheet>

        <v-sheet
          class="time"
          v-html="time"
        />
      </div>

      <v-card-subtitle
        style="overflow:hidden; white-space:nowrap; text-overflow: ellipsis;"
        :title="mark.medium?.name || mark.medium?.basename || ''"
        class="mt-4"
      >{{ mark.medium?.name || mark.medium?.basename || t('common.unknown') }}
      </v-card-subtitle>
      <v-card-text class="item-mark__meta">
        <v-chip
          v-if="markChip"
          :variant="markChip.muted ? 'flat' : 'tonal'"
          :color="markChip.muted ? undefined : markChip.color"
          :style="markChip.muted ? {'--card-tag-accent': markChip.color || 'rgb(var(--v-theme-on-surface))'} : undefined"
          :class="['item-mark__chip', {
            'tag-chip--muted': markChip.muted,
            'tag-chip--colored': markChip.muted && markChip.colored,
          }]"
          :title="markChip.title"
          size="small"
        >
          <v-icon
            start
            size="small"
            :color="markChip.iconColor"
          >mdi-{{ markChip.icon }}</v-icon>
          <span>{{ markChip.text }}</span>
        </v-chip>
      </v-card-text>
    </v-card>

    <div
      v-if="selectable && canSelect"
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
          :icon="selected ? 'mdi-check' : 'mdi-plus'"
        />
      </button>
    </div>
  </div>
</template>

<script setup lang="ts">
import {ref, computed, watch, onMounted, onUnmounted} from 'vue'
import type {PropType} from 'vue'
import {useAppStore} from '@/stores/app'
import {useDialogsStore} from '@/stores/dialogs'
import {useItemsStore} from '@/stores/items'
import {usePlayerStore} from '@/stores/player'
import {useContextMenu} from '@/stores/contextMenu'
import {useI18n} from 'vue-i18n'
import {useSettingsStore} from '@/stores/settings'
import {resolveTagChipColor} from '@shared/tagChipColor'
import {useEventBus} from '@/utils/eventBus'
import {useLazyInView} from '@/composable/useLazyInView'
import {loadMarkImageDisplayUrl} from '@/utils/markThumb'
import {checkFileExists as checkPathExists} from '@/services/fileService'
import {getReadableDuration} from '@/services/formatUtils'
import {toPlayableMediaItem} from '@/utils/mediaItem'
import {typedApi} from '@/services/typedApi'
import {setNotification} from '@/services/notificationService'
import ItemPreviewVideo from '@/components/items/ItemPreviewVideo.vue'
import type {ContextMenuEntry, MarkItem} from '@/types/stores'
import {
  DEFAULT_BOOKMARK_ICON,
  isChapterMark,
  normalizeMarkIcon,
} from '@/utils/markAdding'

interface ItemMarkerMedium {
  id?: number
  path?: string
  name?: string
  basename?: string
}

interface ItemMarkerTag {
  color?: string
  name?: string
  meta?: { id?: number; icon?: string }
}

interface ItemMarkerMark extends MarkItem {
  time?: number
  end?: number
  type?: string
  text?: string
  icon?: string
  tagId?: number
  mediumId?: number
  medium?: ItemMarkerMedium
  tag?: ItemMarkerTag & { id?: number; metaId?: number }
}

const props = defineProps({
  mark: {
    type: Object as PropType<ItemMarkerMark>,
    required: true,
  },
  plainCard: {
    type: Boolean,
    default: false,
  },
  selectable: {
    type: Boolean,
    default: false,
  },
  /** When true, only ranged clips (with end time) show a checkbox / accept card click select. */
  requireRange: {
    type: Boolean,
    default: false,
  },
  selected: {
    type: Boolean,
    default: false,
  },
})

const emit = defineEmits<{
  'update:selected': [value: boolean, meta?: {shiftKey?: boolean}]
}>()

const appStore = useAppStore()
const itemsStore = useItemsStore()
const dialogsStore = useDialogsStore()
const playerStore = usePlayerStore()
const contextMenuStore = useContextMenu()
const {t} = useI18n()
const settingsStore = useSettingsStore()
const eventBus = useEventBus()

const rootRef = ref<HTMLElement | null>(null)
const {wasInView} = useLazyInView(rootRef)
const thumb = ref<string | undefined>(undefined)
const isFileExists = ref(false)
const bigPreview = ref(false)

const videoMedia = computed(() => toPlayableMediaItem(props.mark.medium))
const markId = computed(() => Number(props.mark.id))
const isChapter = computed(() => isChapterMark({
  type: props.mark.type,
  icon: props.mark.icon,
  tagId: props.mark.tagId ?? props.mark.tag?.id ?? null,
}))
const markIcon = computed(() => {
  if (props.mark.type === 'scene') return 'movie-open-outline'
  if (props.mark.type === 'bookmark') {
    return normalizeMarkIcon(props.mark.icon, DEFAULT_BOOKMARK_ICON)
  }
  return DEFAULT_BOOKMARK_ICON
})

const markChip = computed(() => {
  const mark = props.mark
  const muted = settingsStore.mute_card_tag_colors !== '0'
  if (mark.type === 'meta') {
    const color = resolveTagChipColor((mark.tag?.meta as {color?: boolean} | undefined)?.color ?? true, mark.tag?.color)
    return {
      muted, color, colored: Boolean(color), iconColor: undefined as string | undefined,
      icon: String(mark.tag?.meta?.icon || 'tag'),
      text: mark.tag?.name || t('common.unknown'),
      title: undefined as string | undefined,
    }
  }
  if (mark.type === 'favorite') {
    return {
      muted, color: '#e91e63', colored: true, iconColor: muted ? undefined : 'pink',
      icon: 'heart', text: t('meta.default_names.favorite'), title: undefined as string | undefined,
    }
  }
  if (isChapter.value) {
    return {
      muted, color: '#009688', colored: true, iconColor: undefined as string | undefined,
      icon: String(markIcon.value), text: mark.text || t('player.auto_chapters'), title: mark.text || undefined,
    }
  }
  if (mark.type === 'bookmark') {
    return {
      muted, color: '#f44336', colored: true, iconColor: muted ? undefined : 'red',
      icon: String(markIcon.value), text: mark.text || t('meta.default_names.bookmark'), title: mark.text || undefined,
    }
  }
  return null
})

const markTime = computed(() => Number(props.mark.time) || 0)
const markEnd = computed(() => {
  const end = props.mark.end
  return typeof end === 'number' ? end : null
})
const canSelect = computed(() => {
  if (!props.selectable) return false
  if (props.requireRange) return markEnd.value != null
  return true
})

const onCardClick = (event: MouseEvent) => {
  if (!props.selectable || !canSelect.value) return
  emit('update:selected', !props.selected, {shiftKey: event.shiftKey})
}

const onSelectClick = (event: MouseEvent) => {
  emit('update:selected', !props.selected, {shiftKey: event.shiftKey})
}

async function openMark() {
  const media = videoMedia.value
  if (!media) return
  await itemsStore.playVideo({
    video: media,
    time: markTime.value,
  })
}

async function editMark() {
  await openMark()
  playerStore.studioMode = true
  playerStore.marksVisible = true
  dialogsStore.openMarkEditing({
    id: markId.value,
    type: typeof props.mark.type === 'string' ? props.mark.type : null,
    text: typeof props.mark.text === 'string' ? props.mark.text : null,
    icon: typeof props.mark.icon === 'string' ? props.mark.icon : null,
    time: markTime.value,
    end: markEnd.value,
    tagId: Number(props.mark.tagId ?? props.mark.tag?.id) || null,
    tag: props.mark.tag
      ? {
          id: Number(props.mark.tag.id) || null,
          metaId: Number(props.mark.tag.metaId ?? props.mark.tag.meta?.id) || null,
          color: typeof props.mark.tag.color === 'string' ? props.mark.tag.color : null,
        }
      : null,
    metaId: Number(props.mark.metaId) || null,
    meta: props.mark.tag?.meta
      ? {id: Number(props.mark.tag.meta.id) || null}
      : null,
  })
}

function selectMark(event?: MouseEvent | null) {
  const id = markId.value
  if (!Number.isFinite(id) || id <= 0) return
  if (itemsStore.type === 'mark') {
    itemsStore.toggleSelect(event ?? null, {id})
    return
  }
  emit('update:selected', !props.selected, {shiftKey: Boolean(event?.shiftKey)})
}

function deleteMark() {
  const id = markId.value
  if (!Number.isFinite(id) || id <= 0) return
  dialogsStore.confirm.checkBox = false
  dialogsStore.confirm.checkBox2 = false
  dialogsStore.confirm.checkBox2RequiresPrimary = false
  dialogsStore.confirm.checkBoxText = t('actions.delete_permanently')
  dialogsStore.confirm.checkBox2Text = ''
  dialogsStore.confirm.text = t('markers.delete_selected_confirm', {count: 1})
  dialogsStore.confirm.action = async () => {
    const permanent = Boolean(dialogsStore.confirm.checkBox)
    try {
      await typedApi.deleteMark(id, {permanent})
      itemsStore.selection = itemsStore.selection.filter((entry) => Number(entry) !== id)
      eventBus.emit('markers:reload')
      setNotification({
        type: 'success',
        title: permanent
          ? t('markers.delete_selected_done', {count: 1})
          : t('notifications_text.items_moved_to_trash'),
      })
    } catch (error) {
      console.warn('Failed deleting mark', id, error)
      setNotification({
        type: 'warning',
        title: t('markers.delete_selected_failed'),
      })
    }
  }
  dialogsStore.confirm.show = true
}

function showContextMenu(event: MouseEvent) {
  event.preventDefault()
  const id = markId.value
  const isSelected = props.selected || itemsStore.selection.includes(id)
  const content: ContextMenuEntry[] = [
    {
      name: t('documentation.open'),
      type: 'item',
      icon: 'open-in-app',
      disabled: !videoMedia.value,
      action: openMark,
    },
    {
      name: t('common.edit'),
      type: 'item',
      icon: 'pencil',
      disabled: !videoMedia.value,
      action: editMark,
    },
    {
      name: isSelected ? t('appbar.buttons.unselect') : t('appbar.buttons.select'),
      type: 'item',
      icon: isSelected ? 'checkbox-blank-outline' : 'checkbox-marked-outline',
      action: (ev?: unknown) => selectMark(ev as MouseEvent),
    },
    {type: 'divider'},
    {
      name: t('common.delete'),
      type: 'item',
      icon: 'delete',
      color: 'red',
      action: deleteMark,
    },
  ]
  contextMenuStore.showContextMenu({
    content,
    x: event.clientX,
    y: event.clientY,
    targetItemId: id,
  })
}

const time = computed(() => {
  const startTime = getReadableDuration(markTime.value)
  if (markEnd.value != null) {
    return startTime + " – " + getReadableDuration(markEnd.value)
  }
  return startTime
})

const clipDurationSec = computed(() => {
  if (markEnd.value == null) return 0
  return Math.max(0, markEnd.value - markTime.value)
})

const clipDurationLabel = computed(() => {
  if (clipDurationSec.value <= 0) return ''
  return getReadableDuration(clipDurationSec.value)
})

const loadThumb = async () => {
  try {
    thumb.value = await loadMarkImageDisplayUrl({
      markId: props.mark.id,
      mediaPath: appStore.mediaPath,
      mediaId: props.mark.medium?.id || props.mark.mediumId,
    })
  } catch {
    // Ignore thumb load failures; placeholder stays visible.
  }
}

const checkMarkFileExists = async () => {
  const mediumPath = props.mark.medium?.path
  isFileExists.value = mediumPath ? await checkPathExists(mediumPath) : false
}

const handleUpdateMarkImage = (id: unknown) => {
  if (props.mark.id === id) {
    void loadThumb()
  }
}

watch(wasInView, (visible) => {
  if (!visible) return
  void loadThumb()
  void checkMarkFileExists()
})

watch(() => props.mark.id, () => {
  void loadThumb()
  void checkMarkFileExists()
})

onMounted(() => {
  eventBus.on('updateMarkImage', handleUpdateMarkImage)
})

onUnmounted(() => {
  eventBus.off('updateMarkImage', handleUpdateMarkImage)
})
</script>

<style lang="scss">
.item-mark {
  // Content follows the real card width (vars come from the grid layout), like other cards.
  --mark-scale: calc(var(--card-flag-scale, 0.5) * 2);
  // Paddings shrink faster than content on small cards (and stay put from "M" up).
  --mark-pad: min(1, calc(var(--mark-scale) * var(--mark-scale)));
  position: relative;

  .v-card-subtitle {
    font-size: calc(var(--card-description-font-size, 1rem) * 0.875);
    margin-top: calc(10px * var(--mark-pad)) !important;
    padding: calc(4px * var(--mark-pad)) calc(16px * var(--mark-pad)) calc(10px * var(--mark-pad));
  }

  .v-card-text {
    padding: calc(16px * var(--mark-pad));
    padding-top: 0;
  }

  .item-mark__chip {
    max-width: 100%;
  }

  .item-mark__chip.tag-chip--muted {
    background: color-mix(in srgb, rgb(var(--v-theme-surface)), var(--card-tag-accent) 10%) !important;
    color: rgb(var(--v-theme-on-surface)) !important;
    opacity: 1;
  }

  .item-mark__chip.tag-chip--muted.tag-chip--colored {
    background: color-mix(in srgb, rgb(var(--v-theme-surface)), var(--card-tag-accent) var(--card-tag-color-share, 32%)) !important;
  }

  .v-card-text .v-chip {
    height: calc(24px * var(--mark-scale));
    font-size: calc(0.75rem * var(--mark-scale));
    padding-inline: calc(12px * var(--mark-scale));

    .v-icon {
      font-size: 1.35em;
    }
  }

  .item-mark__preview {
    position: relative;
    aspect-ratio: 16 / 9;
    overflow: hidden;
    cursor: pointer;
    border-radius: 4px;

    .video-preview-host--compact {
      position: absolute;
      inset: 0;
      height: 100%;
      border-radius: inherit;
    }

    .video-preview-container,
    .video-preview-host__anchor {
      border-radius: inherit;
    }

    .video-preview-container {
      height: 100%;
    }
  }

  &.no-file {
    .thumb {
      filter: saturate(0.45) opacity(75%);
    }
  }

  .time {
    pointer-events: none;
    position: absolute;
    bottom: 5px;
    right: 5px;
    background: rgba(40, 42, 52, 0.28);
    backdrop-filter: blur(16px) saturate(160%);
    -webkit-backdrop-filter: blur(16px) saturate(160%);
    color: #fff;
    font-weight: 400;
    font-variant-numeric: tabular-nums;
    padding: 0 7px;
    border-radius: 15px;
    font-size: calc(14px * var(--mark-scale));
    z-index: 3;
  }

  .item-mark__duration {
    pointer-events: none;
    position: absolute;
    top: 5px;
    right: 5px;
    background: rgba(40, 42, 52, 0.28);
    backdrop-filter: blur(16px) saturate(160%);
    -webkit-backdrop-filter: blur(16px) saturate(160%);
    color: #fff;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    padding: 0 7px;
    border-radius: 15px;
    font-size: calc(13px * var(--mark-scale));
    z-index: 3;
  }
}
</style>
