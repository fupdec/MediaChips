<template>
  <v-alert v-if="overlaps.length" type="warning" variant="tonal" density="compact" rounded="lg" class="mb-3">
    {{ t('media.type.overlap', {extensions: overlaps.join(', ')}) }}
  </v-alert>
</template>

<script setup lang="ts">
import {computed} from 'vue'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {parseMediaTypeExtensions} from '@/utils/mediaType'

/** Warns that other sections already use some of the extensions. `id` is the section being edited. */
const props = defineProps<{extensions: string[]; id?: number}>()
const app = useAppStore()
const {t} = useI18n()
const overlaps = computed(() => {
  const used = new Set(app.mediaTypes.filter(row => row.id !== props.id)
    .flatMap(row => parseMediaTypeExtensions(row.extensions)))
  return parseMediaTypeExtensions(props.extensions?.join(',')).filter(ext => used.has(ext))
})
</script>
