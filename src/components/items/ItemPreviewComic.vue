<template>
  <div :class="{ 'no-file': !isFileExists }">
    <v-responsive
      v-if="isViewCard"
      v-ripple="{ class: 'text-primary' }"
      :aspect-ratio="previewAspect ?? COMIC_CARD_ASPECT"
      class="comic-preview-container"
      @click.stop="read"
    >
      <v-img
        v-if="thumb && !thumbFailed"
        :src="thumb"
        class="comic-preview-container__cover"
        :class="{'comic-preview-container__cover--stretch': !previewAspect}"
        @error="onThumbError"
      />
      <MediaThumbPlaceholder
        v-else
        type="comic"
        :file-path="media?.path"
        class="comic-preview-container__cover"
      />

      <div v-if="pagesLabel || finished" class="comic-preview-container__pages">
        <v-icon
          v-if="finished"
          v-tooltip:top="t('comics.finished')"
          icon="mdi-check-circle"
          color="success"
          size="16"
        />
        {{ pagesLabel }}
      </div>
    </v-responsive>
  </div>
</template>

<script setup lang="ts">
import {computed, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import path from 'path-browserify'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {buildLocalFileUrl} from '@/services/fileService'
import {ensureComicCover} from '@/services/comicCovers'
import {CARD_THUMB_MAX_EDGE, resolveMediaThumbDisplayUrl} from '@/utils/thumbSource'
import {COMIC_CARD_ASPECT} from '@/utils/gridLayout'
import {openComic} from '@/utils/openComic'
import type {MediaItem} from '@/types/stores'
import MediaThumbPlaceholder from '@/components/items/MediaThumbPlaceholder.vue'

const props = defineProps<{
  media: MediaItem
  isFileExists?: boolean
  /** Picture ratio set for a custom section. */
  previewAspect?: number | null
}>()

const {t} = useI18n()
const appStore = useAppStore()
const itemsStore = useItemsStore()
const thumbFailed = ref(false)

const isViewCard = computed(() => [1, 4, 5].includes(Number(itemsStore.view)))

const thumb = computed(() => {
  const id = props.media?.id
  if (id == null || !appStore.mediaPath) return null
  const version = itemsStore.thumbRefreshKeys[Number(id)]
  if (!version) return resolveMediaThumbDisplayUrl(appStore.mediaPath, 'comics', id)
  return buildLocalFileUrl(path.join(appStore.mediaPath, 'comics/thumbs', `${id}.jpg`), false, version, {maxEdge: CARD_THUMB_MAX_EDGE})
})

watch(thumb, () => { thumbFailed.value = false })

const finished = computed(() => Boolean(Number(props.media.comicFinished)))
const pagesLabel = computed(() => {
  const pages = Number(props.media.pageCount) || 0
  if (!pages) return ''
  const page = Number(props.media.currentPage) || 0
  return page > 0 && !finished.value ? `${page + 1} / ${pages}` : String(pages)
})

async function onThumbError() {
  thumbFailed.value = true
  const id = Number(props.media.id)
  // A refreshed cover that still fails to load has nothing left to try.
  if (itemsStore.thumbRefreshKeys[id]) return
  const comic = await ensureComicCover(id)
  if (!comic) return
  itemsStore.updateItem({id, item: {
    pageCount: comic.pageCount,
    currentPage: comic.currentPage,
    comicFinished: comic.finished,
    series: comic.series,
    seriesNumber: comic.number,
    seriesVolume: comic.volume,
  }})
  itemsStore.refreshThumb(id, {broadcast: false})
}

const read = () => {
  if (props.isFileExists) openComic(props.media)
}
</script>

<style scoped>
.comic-preview-container {
  position: relative;
  background: rgb(120 120 120 / 12%);
  cursor: pointer;
  overflow: hidden;
}

.comic-preview-container__cover {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
}

.comic-preview-container__cover--stretch :deep(.v-img__img) {
  object-fit: fill;
}

.comic-preview-container__pages {
  position: absolute;
  display: flex;
  align-items: center;
  gap: 4px;
  white-space: nowrap;
  right: 6px;
  bottom: 6px;
  padding: 2px 6px;
  border-radius: 4px;
  background: rgb(0 0 0 / 65%);
  color: #fff;
  font-size: 12px;
  line-height: 1.2;
}
</style>
