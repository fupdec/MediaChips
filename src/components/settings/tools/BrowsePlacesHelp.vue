<template>
  <details class="browse-places-help text-caption text-medium-emphasis" @toggle="onToggle">
    <summary>{{ t('settings_labels.tools.browse_places_question') }}</summary>
    <p class="mt-2">{{ t('settings_labels.tools.browse_places_explain') }}</p>
    <p v-if="places" class="mt-2 browse-places-help__list">
      {{ places.length
        ? t('settings_labels.tools.browse_places_list', {places: places.join(', ')})
        : t('media.adding.roots_empty_title') }}
    </p>
    <p v-if="container" class="mt-2">{{ t('settings_labels.tools.browse_places_docker') }}</p>
  </details>
</template>

<script setup lang="ts">
import {ref} from 'vue'
import {useI18n} from 'vue-i18n'
import {typedApi} from '@/services/typedApi'

const {t} = useI18n()
// Null until loaded; stays null when the request fails, so the list is never wrongly shown as empty.
const places = ref<string[] | null>(null)
const container = ref(false)

async function onToggle(event: Event) {
  if (!(event.target as HTMLDetailsElement).open) return
  try {
    const {data} = await typedApi.listBrowsePlaces()
    places.value = data.places.map((place) => data.container ? place.path : place.name)
    container.value = data.container
  } catch (error) {
    console.warn('Failed to load browse places:', error)
  }
}
</script>

<style scoped>
.browse-places-help summary {
  cursor: pointer;
}

.browse-places-help__list {
  overflow-wrap: anywhere;
}
</style>
