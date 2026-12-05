<template>
  <div v-if="available.length" class="tag-suggestions" :class="{'tag-suggestions--compact': compact}">
    <v-menu v-model="helpOpen" :persistent="expandedPreviews.size > 0" :close-on-content-click="false" width="400" max-width="calc(100vw - 32px)" location="top start" offset="8">
      <template #activator="{props: menuProps}">
        <v-btn
          v-bind="menuProps"
          class="tag-suggestions__hint"
          :aria-label="t('tag_suggestions.title')"
          icon="mdi-auto-fix"
          variant="text"
          size="x-small"
        />
      </template>
      <v-card class="tag-suggestions-help" rounded="lg" elevation="8">
        <div class="tag-suggestions-help__title">{{ t('tag_suggestions.title') }}</div>
        <p class="tag-suggestions-help__description">{{ t('tag_suggestions.explanation') }}</p>
        <template v-if="contributors.length">
          <div class="tag-suggestions-help__section">
            <span>{{ t('tag_suggestions.similar_videos') }}</span>
            <span class="tag-suggestions__count">{{ contributors.length }}</span>
          </div>
          <ol class="tag-suggestions-help__videos">
            <li v-for="neighbor in contributors" :key="neighbor.id">
              <div class="tag-suggestions-help__thumb">
                <ItemPreviewVideo
                  v-if="previewMedia.has(neighbor.id)"
                  :media="previewMedia.get(neighbor.id)!"
                  :is-file-exists="availableMedia.has(neighbor.id)"
                  :preview-active="helpOpen"
                  :thumb-url="neighborThumb(neighbor.id) || undefined"
                  preview-host="compact"
                  inline-playback
                  @update-big-preview="setPreviewExpanded(neighbor.id, $event)"
                  @play="helpOpen = false"
                />
                <img
                  v-else-if="!failedThumbs.has(neighbor.id) && neighborThumb(neighbor.id)"
                  :src="neighborThumb(neighbor.id) || undefined"
                  alt=""
                  loading="lazy"
                  decoding="async"
                  @error="failedThumbs.add(neighbor.id)"
                >
                <span v-else class="tag-suggestions-help__placeholder" aria-hidden="true">▶</span>
              </div>
              <div class="tag-suggestions-help__video-details">
                <span class="tag-suggestions-help__video-name">{{ neighbor.name }}</span>
                <div class="tag-suggestions-help__tags">
                  <span
                    v-for="tag in neighbor.tags.slice(0, 2)"
                    :key="`${tag.metaId}:${tag.tagId}`"
                    class="tag-suggestions-help__tag"
                    :style="tagStyle(tag)"
                  >
                    <v-icon :icon="tagIcon(tag)" size="12" class="tag-suggestions__category-icon" aria-hidden="true" />
                    {{ tag.name }}
                  </span>
                  <span v-if="neighbor.tags.length > 2" class="tag-suggestions-help__hidden-tags">+{{ neighbor.tags.length - 2 }}</span>
                </div>
              </div>
            </li>
          </ol>
        </template>
      </v-card>
    </v-menu>
    <div ref="rowEl" class="tag-suggestions__items">
      <button
        v-for="tag in available.slice(0, visibleCount)"
        :key="`${tag.metaId}:${tag.tagId}`"
        type="button"
        class="tag-suggestions__chip"
        :style="tagStyle(tag)"
        :aria-label="t('tag_suggestions.add', {name: tag.name})"
        @click="emit('add', tag)"
      >
        <v-icon :icon="tagIcon(tag)" size="12" class="tag-suggestions__category-icon" aria-hidden="true" />
        <span class="tag-suggestions__name">{{ tag.name }}</span>
        <span class="tag-suggestions__plus" aria-hidden="true">+</span>
      </button>
      <v-menu v-if="available.length > visibleCount" v-model="moreOpen" :close-on-content-click="false" max-width="320" max-height="280" location="bottom end" offset="6">
        <template #activator="{props: menuProps}">
          <button v-bind="menuProps" type="button" class="tag-suggestions__more">
            {{ t('tag_suggestions.more') }}
            <span class="tag-suggestions__count">{{ available.length - visibleCount }}</span>
          </button>
        </template>
        <v-list class="tag-suggestions-menu" density="compact" :lines="false">
          <v-list-item
            v-for="tag in available.slice(visibleCount)"
            :key="`${tag.metaId}:${tag.tagId}`"
            class="tag-suggestions-menu__item"
            :active="false"
            :aria-label="t('tag_suggestions.add', {name: tag.name})"
            @click="emit('add', tag)"
          >
            <v-list-item-title>
              <span class="tag-suggestions-menu__tag" :style="tagStyle(tag)">
                <v-icon :icon="tagIcon(tag)" size="12" class="tag-suggestions__category-icon" aria-hidden="true" />
                <span class="tag-suggestions__name">{{ tag.name }}</span>
              </span>
            </v-list-item-title>
          </v-list-item>
        </v-list>
      </v-menu>
    </div>
    <div class="tag-suggestions__measure" aria-hidden="true" inert>
      <div ref="measureEl" class="tag-suggestions__measure-row">
        <span v-for="tag in available" :key="`${tag.metaId}:${tag.tagId}`" class="tag-suggestions__chip" :style="tagStyle(tag)" data-measure-chip>
          <v-icon :icon="tagIcon(tag)" size="12" class="tag-suggestions__category-icon" />
          <span class="tag-suggestions__name">{{ tag.name }}</span>
          <span class="tag-suggestions__plus">+</span>
        </span>
        <span ref="moreSingleEl" class="tag-suggestions__more">{{ t('tag_suggestions.more') }}<span class="tag-suggestions__count">1</span></span>
        <span ref="moreDoubleEl" class="tag-suggestions__more">{{ t('tag_suggestions.more') }}<span class="tag-suggestions__count">10</span></span>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import {computed, nextTick, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {typedApi} from '@/services/typedApi'
import {useAppStore} from '@/stores/app'
import {resolveTagChipColor} from '@shared/tagChipColor'
import {loadMediaThumbUrl} from '@/utils/mediaThumbLoader'
import ItemPreviewVideo from '@/components/items/ItemPreviewVideo.vue'
import type {MediaItem} from '@/types/stores'
import {checkFileExists} from '@/services/fileService'
import {mapWithConcurrency} from '@/utils/mapWithConcurrency'
import {fitTagSuggestions} from '@/utils/fitTagSuggestions'

export type EditorTagSuggestion = {
  tagId: number
  metaId: number
  name: string
  count: number
  neighborIds?: number[]
}

const props = defineProps<{
  mediaId: number
  compact?: boolean
  metaIds: number[]
  selected: string[]
}>()
const emit = defineEmits<{add: [tag: EditorTagSuggestion]}>()
const {t} = useI18n()
const appStore = useAppStore()
const previewMedia = ref(new Map<number, MediaItem>())
const availableMedia = ref(new Set<number>())
const expandedPreviews = ref(new Set<number>())
function setPreviewExpanded(id: number, expanded: boolean) {
  if (expanded) expandedPreviews.value.add(id)
  else expandedPreviews.value.delete(id)
}
const failedThumbs = ref(new Set<number>())
function neighborThumb(id: number) {
  return loadMediaThumbUrl(appStore.mediaPath, 'videos', id, {maxEdge: 240})
}

const helpOpen = ref(false)
const moreOpen = ref(false)
const suggestions = ref<EditorTagSuggestion[]>([])
const neighbors = ref<Array<{id: number; name: string}>>([])

function tagIcon(tag: EditorTagSuggestion) {
  return `mdi-${appStore.getMetaById(tag.metaId)?.icon || 'tag-outline'}`
}

function tagStyle(tag: EditorTagSuggestion) {
  const color = resolveTagChipColor(appStore.getMetaById(tag.metaId)?.color, appStore.getTagById(tag.tagId)?.color)
  return {'--suggestion-color': color || 'rgb(var(--v-theme-primary))'}
}

const available = computed(() => {
  const selected = new Set(props.selected)
  const allowed = new Set(props.metaIds)
  return suggestions.value.filter(tag => {
    const catalogTag = appStore.getTagById(tag.tagId)
    return allowed.has(tag.metaId)
      && Number(catalogTag?.metaId) === tag.metaId
      && !selected.has(`${tag.metaId}:${tag.tagId}`)
  }).sort((a, b) => {
    const favorite = (id: number) => [true, 1, '1'].includes(appStore.getTagById(id)?.favorite ?? false) ? 1 : 0
    return favorite(b.tagId) - favorite(a.tagId) || b.count - a.count
  })
})
const rowEl = ref<HTMLElement | null>(null)
const measureEl = ref<HTMLElement | null>(null)
const moreSingleEl = ref<HTMLElement | null>(null)
const moreDoubleEl = ref<HTMLElement | null>(null)
const visibleCount = ref(0)
function measureFit() {
  if (!rowEl.value || !measureEl.value) return
  const widths = [...measureEl.value.querySelectorAll<HTMLElement>('[data-measure-chip]')]
    .map(el => el.getBoundingClientRect().width)
  visibleCount.value = fitTagSuggestions(rowEl.value.clientWidth, widths, hidden =>
    (hidden < 10 ? moreSingleEl.value : moreDoubleEl.value)?.getBoundingClientRect().width ?? 0)
}
watch([rowEl, measureEl], ([row, measure], _, onCleanup) => {
  if (!row || !measure) return
  measureFit()
  if (typeof ResizeObserver === 'undefined') return
  const observer = new ResizeObserver(measureFit)
  observer.observe(row)
  observer.observe(measure)
  onCleanup(() => observer.disconnect())
}, {flush: 'post'})
watch(visibleCount, count => {
  if (count >= available.value.length) moreOpen.value = false
})
watch(available, async () => {
  await nextTick()
  measureFit()
}, {flush: 'post'})

const contributors = computed(() => {
  const ids = new Set(available.value.flatMap(tag => tag.neighborIds ?? []))
  return neighbors.value.filter(neighbor => ids.has(neighbor.id)).map(neighbor => ({
    ...neighbor,
    tags: available.value.filter(tag => tag.neighborIds?.includes(neighbor.id)),
  }))
})

watch(() => [helpOpen.value, props.mediaId, appStore.dbPath, appStore.localhost] as const, async ([open], _, onCleanup) => {
  let stale = false
  onCleanup(() => { stale = true })
  expandedPreviews.value.clear()
  if (!open) return
  previewMedia.value = new Map()
  availableMedia.value = new Set()
  const ids = contributors.value.map(neighbor => neighbor.id)
  if (!ids.length) return
  try {
    const {data} = await typedApi.getMediaBasics({ids})
    if (stale) return
    const media = (data?.items ?? []).filter(item => ids.includes(item.id) && Boolean(item.path)) as MediaItem[]
    previewMedia.value = new Map(media.map(item => [item.id, item]))
    await mapWithConcurrency(media, 3, async item => {
      const exists = await checkFileExists(item.path || '').catch(() => false)
      if (!stale && exists) availableMedia.value.add(item.id)
    })
  } catch {
    // Keep static covers when playback details cannot be loaded.
  }
})

watch(() => [props.mediaId, appStore.dbPath, appStore.localhost] as const, async ([mediaId], _, onCleanup) => {
  let stale = false
  onCleanup(() => { stale = true })
  suggestions.value = []
  neighbors.value = []
  failedThumbs.value = new Set()
  if (!mediaId) return
  try {
    const {data} = await typedApi.suggestTagsFromSimilar({seedId: mediaId, method: 'clip', apply: false})
    if (stale) return
    suggestions.value = data?.suggestions ?? []
    neighbors.value = data?.neighbors ?? []
  } catch {
    // Optional hints must never interrupt editing or show a toast on every card.
  }
}, {immediate: true})
</script>

<style scoped>
.tag-suggestions {
  --suggestion-icon-size: 18px;
  --suggestion-icon-gap: 10px;
  display: flex;
  align-items: center;
  gap: var(--suggestion-icon-gap);
  min-width: 0;
  padding: 2px var(--prop-row-pad-y, 4px) 2px var(--prop-row-pad-x, 12px);
  margin-top: 8px;
}
.tag-suggestions--compact {
  --suggestion-icon-size: 15px;
  --suggestion-icon-gap: 6px;
}
.tag-suggestions__items {
  display: flex;
  align-items: center;
  gap: 6px;
  flex: 1;
  min-width: 0;
}
.tag-suggestions__measure {
  position: absolute;
  width: 0;
  height: 0;
  overflow: hidden;
  visibility: hidden;
  pointer-events: none;
}
.tag-suggestions__measure-row {
  display: flex;
  align-items: center;
  gap: 6px;
  width: max-content;
}
.tag-suggestions__hint {
  flex: 0 0 var(--suggestion-icon-size);
  width: var(--suggestion-icon-size);
  min-width: var(--suggestion-icon-size);
  height: 28px;
  color: rgb(var(--v-theme-primary));
  opacity: 0.65;
}
.tag-suggestions__hint :deep(.v-icon) {
  width: var(--suggestion-icon-size);
  height: var(--suggestion-icon-size);
  font-size: var(--suggestion-icon-size);
}
.tag-suggestions__chip,
.tag-suggestions__more {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  min-width: 0;
  border: 0;
  color: rgb(var(--v-theme-on-surface));
  font: inherit;
  font-size: 12px;
  font-weight: 500;
  line-height: 18px;
  cursor: pointer;
  transition: background-color 140ms ease, border-color 140ms ease;
}
.tag-suggestions__chip {
  flex: 0 0 auto;
  height: 28px;
  max-width: 180px;
  padding: 0 9px;
  border: 1px solid color-mix(in srgb, var(--suggestion-color) 18%, transparent);
  border-radius: 9px;
  background: color-mix(in srgb, var(--suggestion-color) 9%, transparent);
}
.tag-suggestions__chip:hover {
  background: color-mix(in srgb, var(--suggestion-color) 17%, transparent);
  border-color: color-mix(in srgb, var(--suggestion-color) 40%, transparent);
}
.tag-suggestions__category-icon {
  flex: 0 0 auto;
  color: var(--suggestion-color);
}
.tag-suggestions__name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.tag-suggestions__plus {
  margin-inline-start: auto;
  padding-inline-start: 2px;
  font-size: 15px;
  font-weight: 400;
  opacity: 0.45;
}
.tag-suggestions__chip:hover .tag-suggestions__plus {
  color: var(--suggestion-color);
  opacity: 1;
}
.tag-suggestions__more {
  height: 28px;
  flex: 0 0 auto;
  padding: 0 7px;
  border-radius: 8px;
  background: transparent;
  color: rgba(var(--v-theme-on-surface), 0.6);
}
.tag-suggestions__more:hover {
  background: rgba(var(--v-theme-on-surface), 0.05);
  color: rgb(var(--v-theme-on-surface));
}
.tag-suggestions__count {
  font-size: 10px;
  line-height: 16px;
  padding: 0 5px;
  border-radius: 5px;
  background: rgba(var(--v-theme-on-surface), 0.06);
  font-variant-numeric: tabular-nums;
}
.tag-suggestions-help {
  padding: 16px;
  border: thin solid rgba(var(--v-border-color), 0.12);
}
.tag-suggestions-help__title {
  font-size: 13px;
  font-weight: 600;
  line-height: 1.4;
  margin-bottom: 6px;
}
.tag-suggestions-help__description {
  margin: 0;
  font-size: 12px;
  line-height: 1.6;
  color: rgba(var(--v-theme-on-surface), 0.65);
}
.tag-suggestions-help__section {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-top: 16px;
  padding-top: 12px;
  border-top: thin solid rgba(var(--v-border-color), 0.12);
  font-size: 11px;
  font-weight: 500;
  color: rgba(var(--v-theme-on-surface), 0.6);
}
.tag-suggestions-help__videos {
  max-height: 300px;
  overflow-y: auto;
  list-style: none;
  margin: 6px 0 0;
  padding: 0;
}
.tag-suggestions-help__videos li {
  display: flex;
  align-items: center;
  gap: 12px;
  height: 75px;
  padding: 6px 0;
  box-sizing: border-box;
  font-size: 12px;
  line-height: 1.5;
  overflow-wrap: anywhere;
}
.tag-suggestions-help__thumb {
  position: relative;
  width: 112px;
  aspect-ratio: 16 / 9;
  flex: 0 0 112px;
  border-radius: 6px;
  background: rgba(var(--v-theme-on-surface), 0.05);
}
.tag-suggestions-help__thumb img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}
.tag-suggestions-help__placeholder {
  display: grid;
  place-items: center;
  height: 100%;
  font-size: 18px;
  color: rgba(var(--v-theme-on-surface), 0.25);
}
.tag-suggestions-help__video-details {
  flex: 1;
  min-width: 0;
}
.tag-suggestions-help__tags {
  display: flex;
  flex-wrap: nowrap;
  gap: 4px;
  margin-top: 6px;
  min-width: 0;
}
.tag-suggestions-help__tag {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  min-width: 0;
  max-width: 45%;
  overflow: hidden;
  padding: 2px 6px;
  border-radius: 5px;
  background: color-mix(in srgb, var(--suggestion-color) 10%, transparent);
  font-size: 10px;
  line-height: 14px;
  white-space: nowrap;
}
.tag-suggestions-help__hidden-tags {
  flex: 0 0 auto;
  align-self: center;
  font-size: 10px;
  color: rgba(var(--v-theme-on-surface), 0.55);
}
.tag-suggestions-help__video-name {
  display: block;
  font-size: 12px;
  overflow: hidden;
  min-width: 0;
  text-overflow: ellipsis;
  white-space: nowrap;
}
@media (max-width: 480px) {
  .tag-suggestions-help {
    padding: 16px;
  }
  .tag-suggestions-help__thumb {
    width: 112px;
    flex-basis: 112px;
  }
}
.tag-suggestions-menu {
  min-width: 220px;
  max-height: 280px;
  overflow-y: auto;
  padding: 4px 0;
}
.tag-suggestions-menu__item {
  min-height: 34px;
  padding: 6px 12px;
}
.tag-suggestions-menu__tag {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  min-width: 0;
  max-width: 100%;
}
.tag-suggestions-menu__item :deep(.v-list-item-title) {
  font-size: 14px;
  line-height: 20px;
  font-weight: 400;
}
.tag-suggestions__chip:focus-visible,
.tag-suggestions__more:focus-visible {
  outline: 2px solid rgb(var(--v-theme-primary));
  outline-offset: 2px;
}
</style>
