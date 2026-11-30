<template>
  <WidgetMediaRow
    :title="t('home.widgets.rediscover')"
    icon="mdi-treasure-chest-outline"
    :items="items"
    :loading="loading"
    :hint="t('home.widgets.rediscover_hint')"
    :show-view-all="false"
    :show-shuffle="true"
    :shuffle-loading="loading"
    variant="favorite"
    @open="emit('open', $event)"
    @shuffle="load"
  />
</template>

<script setup lang="ts">
import {onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {typedApi} from '@/services/typedApi'
import {useAppStore} from '@/stores/app'
import {loadHomeMediaThumbs} from '@/utils/homeMediaThumbs'
import WidgetMediaRow from '@/components/widgets/WidgetMediaRow.vue'
import type {MediaItem} from '@/types/stores'

const props = withDefaults(defineProps<{limit?: number}>(), {limit: 12})
const emit = defineEmits<{open: [item: MediaItem]}>()

const {t} = useI18n()
const store = useAppStore()

const items = ref<MediaItem[]>([])
const loading = ref(true)
let generation = 0

async function load() {
  const current = ++generation
  loading.value = true
  try {
    const response = await typedApi.getHomeRediscover({limit: props.limit})
    const next = response.data?.items ?? []
    await loadHomeMediaThumbs(next, store.mediaTypes, store.mediaPath)
    if (current === generation) items.value = next
  } catch (error) {
    if (current !== generation) return
    console.error(error)
    items.value = []
  } finally {
    if (current === generation) loading.value = false
  }
}

onMounted(() => void load())
watch(() => props.limit, () => void load())
</script>
