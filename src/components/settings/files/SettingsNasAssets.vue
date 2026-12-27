<template>
  <v-switch
    class="mt-3"
    color="primary"
    :label="t('background_tasks.nasAuto')"
    :model-value="enabled"
    :disabled="busy || enabled === undefined"
    hide-details
    @update:model-value="save(!!$event)"
  />
</template>

<script setup lang="ts">
import {watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {useNasAutoAssets} from '@/composable/useNasAutoAssets'

const {t} = useI18n()
const app = useAppStore()
const {enabled, busy, load, save} = useNasAutoAssets()
watch(() => app.dbPath, load, {immediate: true})
</script>
