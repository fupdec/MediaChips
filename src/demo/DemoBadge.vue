<template>
  <div class="demo-badge" role="note">
    <v-icon size="16" icon="mdi-flask-outline"/>
    <v-tooltip :text="t('demo.read_only_text')" max-width="420">
      <template #activator="{ props }">
        <span v-bind="props" class="demo-badge__label" tabindex="0">{{ t('demo.badge') }}</span>
      </template>
    </v-tooltip>
    <a
      class="demo-badge__link"
      :href="DEMO_DOWNLOAD_URL"
      target="_blank"
      rel="noopener"
    >{{ t('demo.download') }}</a>
  </div>
</template>

<script setup lang="ts">
import {useI18n} from 'vue-i18n'

const DEMO_DOWNLOAD_URL = 'https://mediachips.app/'

const {t} = useI18n()
</script>

<style scoped>
.demo-badge {
  position: fixed;
  left: 50%;
  bottom: 12px;
  z-index: 3000;
  transform: translateX(-50%);
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 8px 6px 12px;
  border-radius: 999px;
  background: rgb(var(--v-theme-surface));
  color: rgb(var(--v-theme-on-surface));
  box-shadow: 0 4px 16px rgba(0, 0, 0, 0.18);
  font-size: 13px;
  line-height: 1;
  pointer-events: auto;
}

.demo-badge__label {
  font-weight: 500;
}

.demo-badge__link {
  padding: 6px 12px;
  border-radius: 999px;
  background: rgb(var(--v-theme-primary));
  color: rgb(var(--v-theme-on-primary));
  font-weight: 600;
  text-decoration: none;
}
</style>
