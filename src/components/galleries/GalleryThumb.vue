<template>
  <v-img :src="src" @error="recover">
    <template #placeholder>
      <div v-if="count" class="gallery-thumb__state">
        <GalleryCount :count="count"/>
      </div>
    </template>
    <template #error>
      <div class="gallery-thumb__state">
        <v-progress-circular v-if="pending" indeterminate size="24"/>
        <v-btn
          v-else-if="retryable"
          icon="mdi-image-refresh-outline"
          variant="text"
          :title="t('galleries.thumb_retry')"
          :aria-label="t('galleries.thumb_retry')"
          @click.stop="load(true)"
        />
        <v-icon v-else icon="mdi-image-off-outline"/>
        <GalleryCount v-if="count" :count="count"/>
      </div>
    </template>
    <slot/>
  </v-img>
</template>

<script setup lang="ts">
import {computed, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import GalleryCount from './GalleryCount.vue'
import {useAppStore} from '@/stores/app'
import {enqueueImageThumbAndMeta, retryImageThumbAndMeta} from '@/utils/quietMediaBackfill'
import {resolveMediaThumbDisplayUrl} from '@/utils/thumbSource'

const props = defineProps<{
  mediaId: number
  /** Number of images, shown until the cover is visible. */
  count?: number
  /** Offer another attempt when the preview could not be made. */
  retryable?: boolean
}>()
const {t} = useI18n()
const app = useAppStore()
const original = computed(() => resolveMediaThumbDisplayUrl(app.mediaPath, 'images', props.mediaId) ?? '')
const retry = ref('')
const pending = ref(false)
const src = computed(() => retry.value || original.value)

watch(original, () => {
  retry.value = ''
  pending.value = false
})

// Lite imports may not have a JPEG yet. Let v-img trigger work only for visible images.
function recover() {
  if (!retry.value) void load()
}

async function load(again = false) {
  const url = original.value
  if (!url || pending.value) return
  pending.value = true
  await (again ? retryImageThumbAndMeta(props.mediaId) : enqueueImageThumbAndMeta(props.mediaId))
  if (original.value !== url) return
  pending.value = false
  // Another visible card may already have completed the shared queue entry.
  retry.value = url + (url.includes('?') ? '&' : '?') + 'retry=' + Date.now()
}
</script>

<style scoped>
.gallery-thumb__state {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 4px;
  height: 100%;
}
</style>
