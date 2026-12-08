<template>
  <div class="lan-phone-hints mt-2">
    <div class="text-caption text-medium-emphasis">
      {{ t('settings_labels.general.phone_access_hint') }}
    </div>

    <div
      v-if="isInstalled"
      class="text-caption text-medium-emphasis mt-2"
    >
      {{ t('settings_labels.general.app_installed') }}
    </div>
  </div>
</template>

<script setup lang="ts">
import {useI18n} from 'vue-i18n'
import {usePwaInstall} from '@/composable/usePwaInstall'

const {t} = useI18n()
const {isInstalled} = usePwaInstall()
</script>
