<template>
  <v-expansion-panels v-if="marks.length" class="media-marks mb-2" variant="accordion" v-model="expandedPanel">
    <v-expansion-panel elevation="0">
      <v-expansion-panel-title class="media-marks__header" hide-actions v-slot="{expanded}">
        <v-icon size="16" class="media-marks__chevron" aria-hidden="true">{{ expanded ? 'mdi-chevron-up' : 'mdi-chevron-down' }}</v-icon>
        <span class="media-marks__heading">{{ t('markers.on_media') }}</span>
        <span class="media-marks__count" aria-hidden="true">{{ marks.length }}</span>
      </v-expansion-panel-title>
      <v-expansion-panel-text>
        <ul class="media-marks__list">
          <li v-for="(mark, index) in marks" :key="mark.id ?? index" class="media-marks__card" :style="{'--mark-color': accent(mark)}">
            <div class="media-marks__frame">
              <img v-if="thumbs[Number(mark.id)]" :src="thumbs[Number(mark.id)]" :alt="label(mark)" loading="lazy" draggable="false">
              <v-icon v-else size="28" class="media-marks__placeholder">mdi-image-outline</v-icon>
              <span class="media-marks__time">{{ formatMarkTimeRange(mark, formatClock) }}</span>
              <span class="media-marks__icon"><v-icon size="15">mdi-{{ getMarkListIcon(mark) }}</v-icon></span>
            </div>
            <div class="media-marks__label" :title="label(mark)">{{ label(mark) || t('common.unknown') }}</div>
          </li>
        </ul>
      </v-expansion-panel-text>
    </v-expansion-panel>
  </v-expansion-panels>
</template>

<script setup lang="ts">
import {ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {loadMarkImageDisplayUrl, ensureMarkThumb, isMarkThumbUnavailable} from '@/utils/markThumb'
import {isRemoteMediaPath} from '@shared/remoteMedia'
import {typedApi} from '@/services/typedApi'
import type {PlayerMark} from '@/types/player'
import {formatMarkTimeRange, getMarkListColor, getMarkListIcon} from '@/composable/playerMarkDisplay'

const STORAGE_KEY = 'mediaMarks.collapsed'
const props = defineProps<{ mediaId: number; videoPath?: string | null }>()
const appStore = useAppStore()
const thumbs = ref<Record<number, string>>({})
const {t} = useI18n()
const marks = ref<PlayerMark[]>([])

const readCollapsed = () => {
  try { return localStorage.getItem(STORAGE_KEY) === '1' } catch { return false }
}
// Open by default; the choice is remembered per viewer.
const expandedPanel = ref<number | undefined>(readCollapsed() ? undefined : 0)
watch(expandedPanel, (value) => {
  try { localStorage.setItem(STORAGE_KEY, value === undefined ? '1' : '0') } catch { /* storage unavailable */ }
})

const formatClock = (seconds: number) => {
  const total = Math.max(0, Math.floor(Number(seconds) || 0))
  const h = Math.floor(total / 3600)
  const m = Math.floor((total % 3600) / 60)
  const s = total % 60
  const pad = (n: number) => String(n).padStart(2, '0')
  return h ? `${h}:${pad(m)}:${pad(s)}` : `${m}:${pad(s)}`
}

const label = (mark: PlayerMark) => String(mark.text || mark.tag?.name || mark['tag.name'] || '')

// Theme color names ("primary") are not valid CSS colors, so map them to the theme variable.
const accent = (mark: PlayerMark) => {
  const color = String(getMarkListColor(mark))
  return color === 'primary' ? 'rgb(var(--v-theme-primary))' : color
}

let requestId = 0
// Frames come from the cached mark thumbs; missing ones are cut one by one (local files only).
async function loadThumbs(mediaId: number, current: number) {
  const mediaPath = appStore.mediaPath
  if (!mediaPath) return
  for (const mark of marks.value) {
    if (current !== requestId) return
    if (mark.id == null) continue
    const markId = Number(mark.id)
    const show = async () => {
      const url = await loadMarkImageDisplayUrl({markId, mediaPath, mediaId})
      if (current === requestId && !isMarkThumbUnavailable(url)) thumbs.value = {...thumbs.value, [markId]: url}
      return url
    }
    try {
      const url = await show()
      if (isMarkThumbUnavailable(url) && props.videoPath && !isRemoteMediaPath(props.videoPath)) {
        await ensureMarkThumb({mark, mediaId, mediaPath, videoPath: props.videoPath})
        await show()
      }
    } catch {
      // Placeholder stays visible.
    }
  }
}
async function load(id: number) {
  const current = ++requestId
  if (!id || id <= 0) { marks.value = []; return }
  try {
    const res = await typedApi.getMarksForVideo(id)
    if (current !== requestId) return
    marks.value = res.data
    thumbs.value = {}
    void loadThumbs(id, current)
  } catch (e) {
    console.error('Failed to load marks:', e)
    if (current === requestId) marks.value = []
  }
}

watch(() => props.mediaId, (id) => { void load(id) }, {immediate: true})
</script>

<style scoped lang="scss">
.media-marks {
  font-size: .8125rem;
  :deep(.v-expansion-panel) {
    overflow: hidden;
    border: 1px solid rgba(var(--v-theme-primary), .16);
    border-radius: var(--edit-deck-radius, 16px) !important;
    background: rgba(var(--v-theme-primary), .03);
    box-shadow: 0 4px 20px -12px rgba(0, 0, 0, .18);
  }
  :deep(.v-expansion-panel-title) { min-height: 28px; padding: 6px 10px; gap: 6px; justify-content: flex-start; }
  :deep(.v-expansion-panel-text__wrapper) { padding: 0; }
  &__heading { font-size: .75rem; font-weight: 500; line-height: 1.2; }
  &__chevron { opacity: .65; }
  &__count { padding: 2px 8px; border-radius: 7px; background: rgba(var(--v-theme-primary), .09); color: rgb(var(--v-theme-primary)); font-size: .6875rem; font-weight: 600; font-variant-numeric: tabular-nums; }
  &__list { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 8px; min-width: 0; margin: 0; padding: 8px 10px 10px; list-style: none; border-top: 1px solid rgba(var(--v-theme-on-surface), .08); }
  &__card { min-width: 0; }
  &__frame { position: relative; display: grid; place-items: center; aspect-ratio: 16 / 9; overflow: hidden; border-radius: 10px; border: 1px solid color-mix(in srgb, var(--mark-color) 45%, transparent); background: rgba(var(--v-theme-on-surface), .06); }
  &__frame img { width: 100%; height: 100%; object-fit: cover; }
  &__placeholder { opacity: .35; }
  &__time { position: absolute; inset-inline-end: 5px; inset-block-end: 5px; padding: 1px 6px; border-radius: 6px; background: rgba(0, 0, 0, .72); color: #fff; font-size: .6875rem; font-weight: 600; font-variant-numeric: tabular-nums; }
  &__icon { position: absolute; inset-inline-start: 5px; inset-block-start: 5px; display: grid; place-items: center; width: 22px; height: 22px; border-radius: 6px; background: var(--mark-color); color: #fff; }
  &__label { margin-top: 4px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: .75rem; }
}
</style>
