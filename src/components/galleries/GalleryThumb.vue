<template>
  <v-img :src="src" @error="recover">
    <template #error>
      <v-progress-circular v-if="pending" indeterminate size="24" />
      <v-icon v-else icon="mdi-image-off-outline" />
    </template>
    <slot />
  </v-img>
</template>

<script setup lang="ts">
import {computed, ref, watch} from 'vue'
import {useAppStore} from '@/stores/app'
import {enqueueImageThumbAndMeta} from '@/utils/quietMediaBackfill'
import {resolveMediaThumbDisplayUrl} from '@/utils/thumbSource'

const props = defineProps<{mediaId: number}>()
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
async function recover() {
  const url = original.value
  if (!url || pending.value || retry.value) return
  pending.value = true
  await enqueueImageThumbAndMeta(props.mediaId)
  if (original.value !== url) return
  pending.value = false
  // Another visible card may already have completed the shared queue entry.
  retry.value = url + (url.includes('?') ? '&' : '?') + 'retry=' + Date.now()
}
</script>
