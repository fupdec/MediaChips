<template>
  <!--
    Read-only "everything about this item" card shown next to the context menu, drawn with the grid
    card classes. With `withHeader` it is a whole card with its picture (tag chips, tabs, search,
    widgets); without, it is the description under a lifted grid card. Chips inside are the regular
    pinned-meta chips, so their clicks, hovers, drags and menus are swallowed: the card is for
    looking, the menu is for acting.
  -->
  <div
    class="ctx-detail"
    :class="{'ctx-detail--standalone': withHeader}"
    :style="rootStyle"
    @click.capture.stop.prevent
    @dblclick.capture.stop.prevent
    @contextmenu.capture.stop.prevent
    @mouseover.capture.stop
    @dragstart.capture.prevent
  >
    <div
      class="item item-view-1 item__size-3 ctx-detail__grid-card"
      :class="[
        source.kind === 'tag' ? 'item-tag' : 'item-media',
        {
          'ctx-detail__grid-card--body': !withHeader,
          favorite: withHeader && !ratingInDescription && showFavorite && Boolean(item?.favorite),
        },
      ]"
      :style="withHeader ? {'--tag-preview-aspect': String(previewAspect)} : undefined"
    >
      <v-card
        class="item_wrapper"
        :color="withHeader ? cardTint : undefined"
        variant="flat"
      >
        <div
          v-if="withHeader"
          class="item_preview ctx-detail__preview"
        >
          <img
            v-if="headerSrc"
            :key="headerSrc"
            :src="headerSrc"
            alt=""
            class="ctx-detail__header-img"
            @error="onHeaderError"
          >
          <v-icon
            v-else
            :icon="placeholderIcon"
            size="48"
            class="ctx-detail__header-icon"
          />
          <div
            v-if="!ratingInDescription && showRating && rating > 0"
            class="item-rating-badge"
            aria-hidden="true"
          >
            <v-icon size="13" icon="mdi-star"/>
            <span>{{ ratingText }}</span>
          </div>
        </div>

        <div class="description">
          <div class="item-title">
            <span :title="itemName">{{ itemName || t('browser_layout.untitled') }}</span>
          </div>
          <div
            v-if="ratingInDescription && ((showRating && rating > 0) || (showFavorite && item?.favorite))"
            class="ctx-detail__rating"
          >
            <v-rating
              v-if="showRating && rating > 0"
              :model-value="rating"
              density="compact"
              half-increments
              readonly
              size="18"
              color="grey-darken-1"
              empty-icon="mdi-star-outline"
              active-color="yellow-darken-3"
            />
            <v-icon
              v-if="showFavorite && item?.favorite"
              size="18"
              color="pink"
              icon="mdi-heart"
            />
          </div>
          <div
            v-if="synonyms"
            class="px-1 synonyms text-medium-emphasis"
            v-html="sanitizeInlineHtml(synonyms)"
          />
          <ItemPinnedMeta
            v-if="item"
            class="ctx-detail__pinned"
            muted-tags
            :item="item"
            :tags="item.tags"
            :values="item.values"
            :type="source.kind"
            :assignment="assignment"
            :is-show-all="true"
            :show-preset="false"
          />
          <div
            v-if="mediaPath"
            class="ctx-detail__path text-medium-emphasis"
          >
            <v-icon size="13" class="ctx-detail__path-icon">mdi-folder-outline</v-icon>
            <span>{{ formatDisplayPath(mediaPath, (item as MediaItem)?.pathSourceName) }}</span>
          </div>
          <div
            v-if="facts.length"
            class="ctx-detail__facts"
          >
            <div
              v-for="fact in facts"
              :key="fact.key"
              class="ctx-detail__fact"
            >
              <div class="ctx-detail__fact-label">{{ fact.label }}</div>
              <div class="ctx-detail__fact-value">{{ fact.value }}</div>
            </div>
          </div>
        </div>
      </v-card>
    </div>
  </div>
</template>

<script setup lang="ts">
import {formatDisplayPath} from '@/utils/displayPath'
import {computed, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import ItemPinnedMeta from '@/components/items/ItemPinnedMeta.vue'
import {useAppStore} from '@/stores/app'
import {useSettingsStore} from '@/stores/settings'
import {typedApi} from '@/services/typedApi'
import {hexToRgba} from '@/services/formatUtils'
import {sanitizeInlineHtml} from '@/utils/sanitizeHtml'
import {buildMediaFacts, buildTagAssignmentFacts} from '@/utils/itemFacts'
import {
  getTagHoverThumbCandidates,
  isThumbUnavailable,
  resolveMediaThumbDisplayUrl,
} from '@/utils/thumbSource'
import {findMediaTypeById, getMediaDeleteAssetFolder} from '@/utils/mediaType'
import {getCachedMediaForHover, loadMediaForHover} from '@/services/mediaHoverCache'
import {
  getCachedPinnedChildMetaForHover,
  getCachedTagForHover,
  loadPinnedChildMetaForHover,
  loadTagForHover,
} from '@/services/tagHoverCache'
import type {AssignedMeta, MediaItem, Tag} from '@/types/stores'
import type {ContextMenuDetailSource} from './contextMenuDetail'

const props = withDefaults(defineProps<{
  source: ContextMenuDetailSource
  width: number
  /** A whole card with its picture on top — for targets that have no grid card to lift. */
  withHeader?: boolean
  /** Background of the card the body continues (so preview and body read as one card). */
  surface?: string | null
  maxHeight?: number | null
}>(), {
  withHeader: false,
  surface: null,
  maxHeight: null,
})

const {t} = useI18n()
const appStore = useAppStore()
const settingsStore = useSettingsStore()

const loadedTag = ref<Tag | null>(null)
const loadedMedia = ref<MediaItem | null>(null)
const loadedAssignment = ref<AssignedMeta[]>([])
const tagCounts = ref<{media: number, tags: number} | null>(null)
const headerCandidates = ref<string[]>([])
const headerIndex = ref(0)
let loadToken = 0

const item = computed((): MediaItem | Tag | null => {
  if (props.source.kind === 'media') return loadedMedia.value ?? props.source.item
  return props.source.item ?? loadedTag.value
})

const tagMetaId = computed(() => (props.source.kind === 'tag' ? props.source.metaId : null))
const meta = computed(() => (tagMetaId.value != null ? appStore.getMetaById(tagMetaId.value) : undefined))

const itemName = computed(() => {
  if (item.value?.name) return String(item.value.name)
  return props.source.kind === 'tag' ? String(props.source.label ?? '') : ''
})

const synonyms = computed(() => (props.source.kind === 'tag' ? String(item.value?.synonyms ?? '') : ''))
const mediaPath = computed(() => (props.source.kind === 'media' ? String(item.value?.path ?? '') : ''))

const mediaType = computed(() => (
  props.source.kind === 'media'
    ? findMediaTypeById(appStore.mediaTypes, props.source.item.mediaTypeId) ?? null
    : null
))

const rating = computed(() => Number(item.value?.rating) || 0)
const showRating = computed(() => props.source.kind === 'media' || Boolean(meta.value?.rating))
const showFavorite = computed(() => props.source.kind === 'media' || Boolean(meta.value?.favorite))
/** Same setting as grid cards: rating and favorite in the description instead of on the preview. */
const ratingInDescription = computed(() =>
  settingsStore.ratingAndFavoriteInCard == '1',
)

const placeholderIcon = computed(() => (
  props.source.kind === 'media'
    ? `mdi-${mediaType.value?.icon || 'file'}`
    : `mdi-${meta.value?.icon || 'tag'}`
))

/** Tag chips outside their own category page need that category's pinned fields to group by. */
const assignment = computed(() => (props.source.kind === 'tag' && props.withHeader ? loadedAssignment.value : []))

const facts = computed(() => {
  if (props.source.kind === 'media') {
    return buildMediaFacts(item.value as MediaItem, {t, mediaType: mediaType.value, includeViews: true})
  }
  return buildTagAssignmentFacts(tagCounts.value, t)
})

/** Media previews are 16:9 in the grid; tag pictures follow their category. */
const previewAspect = computed(() => (
  props.source.kind === 'media' ? 16 / 9 : Number(meta.value?.imageAspectRatio) || 1
))

const ratingText = computed(() => (Number.isInteger(rating.value) ? String(rating.value) : rating.value.toFixed(1)))

/** Same tint as the card in the grid: a coloured media item, or a tag of a colouring category. */
const cardTint = computed(() => {
  const color = item.value?.color
  if (!color || (props.source.kind === 'tag' && !meta.value?.color)) return undefined
  return hexToRgba(String(color), 9)
})

const headerSrc = computed(() => headerCandidates.value[headerIndex.value] ?? null)

const rootStyle = computed(() => ({
  width: `${props.width}px`,
  maxHeight: props.maxHeight ? `${props.maxHeight}px` : undefined,
  '--ctx-detail-surface': props.surface || undefined,
}))

function onHeaderError() {
  headerIndex.value += 1
}

async function loadTagData(tagId: number, metaId: number) {
  const token = ++loadToken
  tagCounts.value = null
  loadedTag.value = getCachedTagForHover(metaId, tagId) ?? null
  loadedAssignment.value = getCachedPinnedChildMetaForHover(metaId) ?? []

  if (props.withHeader) {
    // The main picture reads better than the square avatar at this size.
    const candidates = getTagHoverThumbCandidates({dbPath: appStore.dbPath, metaId, tagId})
    headerCandidates.value = [
      ...candidates.filter((entry) => entry.type === 'main'),
      ...candidates.filter((entry) => entry.type !== 'main'),
    ].map((entry) => entry.url)
    headerIndex.value = 0
  }

  const [tag, pinned, counts] = await Promise.all([
    props.source.kind === 'tag' && props.source.item ? null : loadTagForHover(metaId, tagId),
    props.withHeader ? loadPinnedChildMetaForHover(metaId) : [],
    typedApi.getTagAssignmentCounts(tagId).then((res) => res.data).catch(() => null),
  ])
  if (token !== loadToken) return
  if (tag) loadedTag.value = tag
  loadedAssignment.value = pinned
  tagCounts.value = counts
    ? {media: Number(counts.media) || 0, tags: Number(counts.tags) || 0}
    : null
}

/** A standalone media card may come from a search result or widget without its tags: load them. */
async function loadMediaData(media: MediaItem) {
  const token = ++loadToken
  const mediaTypeId = Number(media.mediaTypeId)
  const url = resolveMediaThumbDisplayUrl(
    appStore.mediaPath,
    getMediaDeleteAssetFolder(mediaType.value ?? undefined) || 'videos',
    media.id,
  )
  headerCandidates.value = url && !isThumbUnavailable(url) ? [url] : []
  headerIndex.value = 0
  loadedMedia.value = Number.isFinite(mediaTypeId) ? getCachedMediaForHover(mediaTypeId, media.id) ?? null : null
  if (!Number.isFinite(mediaTypeId) || media.tags?.length) return
  const loaded = await loadMediaForHover(mediaTypeId, media.id)
  if (token === loadToken && loaded) loadedMedia.value = loaded
}

watch(
  () => (props.source.kind === 'tag'
    ? `tag:${props.source.tagId}:${props.source.metaId}`
    : `media:${props.source.item.id}`),
  () => {
    const source = props.source
    if (source.kind === 'tag') {
      void loadTagData(source.tagId, source.metaId)
    } else if (props.withHeader) {
      void loadMediaData(source.item)
    } else {
      loadedMedia.value = null
    }
  },
  {immediate: true},
)
</script>

<style scoped>
.ctx-detail {
  --ctx-detail-surface: rgb(var(--v-theme-surface));
  overflow-y: auto;
  overscroll-behavior: contain;
  border-radius: 0 0 17px 17px;
  background: var(--ctx-detail-surface);
  color: rgb(var(--v-theme-on-surface));
  /* Under a lifted card the stage casts one shadow for both (.context-menu-stage-shadow). */
  box-shadow: none;
}

/* The surface under the card is opaque, so a tinted (coloured) card is tinted over it. */
.ctx-detail--standalone {
  border-radius: 17px;
  box-shadow: 0 18px 48px rgba(0, 0, 0, 0.45);
}

.ctx-detail__grid-card > .item_wrapper {
  height: auto;
}

/* The body continues the lifted card: the surface comes from the container, corners only below. */
.ctx-detail__grid-card--body > .item_wrapper {
  background: transparent !important;
  border-radius: 0 0 17px 17px;
  box-shadow: none !important;
}

.ctx-detail__preview {
  position: relative;
  aspect-ratio: var(--tag-preview-aspect, 1);
  display: flex;
  align-items: center;
  justify-content: center;
  background: rgba(var(--v-theme-on-surface), 0.06);
}

/* Grid cards swap the badge for full stars on hover; this card has no stars, keep the badge. */
.ctx-detail__grid-card .ctx-detail__preview > .item-rating-badge {
  opacity: 1 !important;
}

.ctx-detail__header-img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  object-position: center 20%;
}

.ctx-detail__header-icon {
  opacity: 0.45;
}

.ctx-detail__path {
  display: flex;
  gap: 6px;
  padding: 6px 4px 0;
  font-size: 0.75rem;
  line-height: 1.35;
  overflow-wrap: anywhere;
}

.ctx-detail__path-icon {
  flex: none;
  margin-top: 1px;
}

/* File facts: label over value in an even grid, set apart from the chips by a hairline. */
.ctx-detail__facts {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(104px, 1fr));
  gap: 10px 14px;
  margin: 10px 4px 4px;
  padding-top: 10px;
  border-top: 1px solid rgba(var(--v-theme-on-surface), 0.1);
}

.ctx-detail__fact {
  min-width: 0;
}

.ctx-detail__fact-label {
  font-size: 0.68rem;
  line-height: 1.2;
  letter-spacing: 0.02em;
  opacity: 0.55;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.ctx-detail__fact-value {
  margin-top: 2px;
  font-size: 0.84rem;
  font-weight: 500;
  line-height: 1.25;
  font-variant-numeric: tabular-nums;
  overflow-wrap: anywhere;
}

.ctx-detail__rating {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 2px 6px;
}

.ctx-detail__pinned {
  pointer-events: none;
}
</style>
