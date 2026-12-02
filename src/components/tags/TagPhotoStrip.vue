<template>
  <div v-if="shown.length" class="tag-photo-strip" role="list" :aria-label="t('tags.photos_tab')">
    <button
      v-for="(photo, index) in shown"
      :key="photo.id"
      type="button"
      class="tag-photo-strip__item"
      role="listitem"
      :title="tagPhotoLabel(photo) || undefined"
      @click="open(index)"
    >
      <v-img :src="photoSrc(photo)" :aspect-ratio="3 / 4" cover />
      <v-icon v-if="photo.favorite" class="tag-photo-strip__heart" size="14" color="pink">mdi-heart</v-icon>
    </button>
    <button
      v-if="hiddenCount > 0"
      type="button"
      class="tag-photo-strip__item tag-photo-strip__more"
      @click="emit('more')"
    >
      <span>+{{ hiddenCount }}</span>
    </button>
  </div>
</template>

<script setup lang="ts">
import {computed, onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {loadTagPhotos} from '@/composable/tagPhotoSlideshow'
import {useAppStore} from '@/stores/app'
import {useEventBus} from '@/utils/eventBus'
import {resolveTagPhotoUrl} from '@/utils/thumbSource'
import {favoritesFirst, tagPhotoLabel, type TagPhoto} from '@shared/tagPhotos'

const VISIBLE = 8

const props = defineProps<{
  tagId: number
  /** Changes when the photos changed, so the strip reloads. */
  version?: number
}>()

const emit = defineEmits<{
  /** The "+N" tile was clicked: show every photo. */
  more: []
}>()

const {t} = useI18n()
const appStore = useAppStore()
const eventBus = useEventBus()
const photos = ref<TagPhoto[]>([])

const ordered = computed(() => favoritesFirst(photos.value))
const shown = computed(() => ordered.value.slice(0, VISIBLE))
const hiddenCount = computed(() => Math.max(0, ordered.value.length - VISIBLE))
const photoSrc = (photo: TagPhoto) => resolveTagPhotoUrl(appStore.dbPath, photo.id)

function open(index: number) {
  eventBus.emit('viewImage', {
    sources: ordered.value.map((photo) => ({src: photoSrc(photo), name: tagPhotoLabel(photo) || t('tags.photos_tab')})),
    index,
  })
}

async function load() {
  if (!props.tagId) {
    photos.value = []
    return
  }
  photos.value = await loadTagPhotos(props.tagId)
}

watch(() => [props.tagId, props.version], load)
onMounted(load)
</script>

<style scoped>
.tag-photo-strip {
  display: flex;
  gap: 8px;
  overflow-x: auto;
  padding: 4px 16px 12px;
}

.tag-photo-strip__item {
  position: relative;
  flex: 0 0 72px;
  padding: 0;
  border: 0;
  border-radius: 10px;
  overflow: hidden;
  background: none;
  cursor: zoom-in;
}

.tag-photo-strip__heart {
  position: absolute;
  left: 3px;
  bottom: 3px;
}

.tag-photo-strip__more {
  display: flex;
  align-items: center;
  justify-content: center;
  aspect-ratio: 3 / 4;
  background: rgba(var(--v-theme-on-surface), 0.08);
  color: inherit;
  font-weight: 600;
  cursor: pointer;
}
</style>
