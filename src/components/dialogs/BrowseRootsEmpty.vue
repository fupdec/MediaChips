<template>
  <v-alert
    type="info"
    variant="tonal"
    density="compact"
    rounded="xl"
    :title="t('media.adding.roots_empty_title')"
  >
    <div class="text-body-2">{{ t('media.adding.roots_empty_text') }}</div>
    <v-btn
      v-if="canConnect"
      class="mt-3"
      color="primary"
      variant="flat"
      rounded="lg"
      size="small"
      prepend-icon="mdi-server-network-outline"
      @click="emit('connect')"
    >
      {{ t('media.adding.roots_empty_connect') }}
    </v-btn>
    <details class="browse-roots-empty__how text-caption mt-3">
      <summary>{{ t('media.adding.roots_empty_how') }}</summary>
      <div class="mt-1">{{ t('media.adding.mounted_roots_empty') }}</div>
    </details>
  </v-alert>
</template>

<script setup lang="ts">
import {useI18n} from 'vue-i18n'

defineProps<{
  /** The dialog can open its own page of network and cloud sources. */
  canConnect?: boolean
}>()

const emit = defineEmits<{connect: []}>()

const {t} = useI18n()
</script>

<style scoped>
.browse-roots-empty__how summary {
  cursor: pointer;
}
</style>
