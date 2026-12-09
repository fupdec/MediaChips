<template>
  <v-card
    v-if="count > 0"
    class="rounded-lg mb-6"
    :class="{'home-widget-plain': !tonal}"
    :variant="tonal ? 'tonal' : 'outlined'"
    :color="tonal ? 'primary' : undefined"
  >
    <v-card-text class="pa-4 d-flex align-center flex-wrap ga-3">
      <v-icon size="28" color="primary">mdi-database-search-outline</v-icon>
      <div class="flex-grow-1 min-width-0">
        <div class="text-subtitle-1 font-weight-medium">{{ t('home.widgets.unidentified') }}</div>
        <div class="text-body-2 text-medium-emphasis">
          {{ t('home.widgets.unidentified_text', {count}) }}
        </div>
      </div>
      <v-btn
        color="primary"
        rounded
        variant="tonal"
        :loading="running"
        @click="identify"
      >
        <v-icon start>mdi-magnify</v-icon>
        {{ t('home.widgets.unidentified_action') }}
      </v-btn>
    </v-card-text>
  </v-card>
</template>

<script setup lang="ts">
import {onMounted, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import {useAutoSceneScrapeBatch} from '@mediachips/plugin-adult/composables/useAutoSceneScrapeBatch'
import {useHomeWidgets} from '@/composable/useHomeWidgets'
import {typedApi} from '@/services/typedApi'
import {useAppStore} from '@/stores/app'
import {usePluginsStore} from '@/stores/plugins'
import {isVideoMediaType} from '@/utils/mediaType'

const {t} = useI18n()
const {tonal} = useHomeWidgets()
const appStore = useAppStore()
const pluginsStore = usePluginsStore()

// Builds without the adult plugin get a stub that lacks this function: the widget stays hidden.
const {runForUnidentified} = useAutoSceneScrapeBatch() as {
  runForUnidentified?: (mediaTypeId: number) => Promise<unknown>
}

const count = ref(0)
const running = ref(false)
const videoTypeIds = ref<number[]>([])

async function refresh() {
  count.value = 0
  if (typeof runForUnidentified !== 'function' || !pluginsStore.isAdultEnabled) return

  try {
    const {data: status} = await typedApi.getSceneScraperStatus()
    if (!status?.configured) return

    videoTypeIds.value = appStore.mediaTypes
      .filter((mediaType) => isVideoMediaType(mediaType) && !mediaType.hidden)
      .map((mediaType) => Number(mediaType.id))

    let total = 0
    for (const mediaTypeId of videoTypeIds.value) {
      total += (await typedApi.getUnidentifiedScenes({mediaTypeId})).data.ids.length
    }
    count.value = total
  } catch {
    // Not configured, plugin missing or server unavailable: nothing to offer.
    count.value = 0
  }
}

async function identify() {
  if (typeof runForUnidentified !== 'function' || running.value) return
  running.value = true
  try {
    for (const mediaTypeId of videoTypeIds.value) {
      await runForUnidentified(mediaTypeId)
    }
  } finally {
    running.value = false
    void refresh()
  }
}

onMounted(refresh)
</script>
