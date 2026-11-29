<template>
  <section v-if="homeHighlights.length" class="home-highlights mb-6">
    <div class="text-overline text-medium-emphasis">{{ t('whats_new_highlights.section_title') }}</div>
    <div class="home-highlights__grid">
      <div v-for="card in homeHighlights" :key="card.id" class="home-highlights__card">
        <v-icon :icon="`mdi-${card.icon}`" color="primary" size="28"/>
        <div class="home-highlights__text">
          <div class="text-subtitle-2 font-weight-medium">{{ t(card.titleKey) }}</div>
          <div class="text-caption text-medium-emphasis">{{ t(card.bodyKey, {days: trialDaysLeft ?? 0}) }}</div>
        </div>
        <v-btn size="small" variant="tonal" color="primary" rounded="pill" @click="runHighlight(card)">
          {{ t(card.actionKey) }}
        </v-btn>
        <v-btn
          icon="mdi-close"
          size="x-small"
          variant="text"
          :aria-label="t('whats_new_highlights.dismiss')"
          v-tooltip:top="t('whats_new_highlights.dismiss')"
          @click="dismissHighlight(card)"
        />
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">
import {useI18n} from 'vue-i18n'
import {useWhatsNewHighlights} from '@/composable/useWhatsNewHighlights'

const {t} = useI18n()
const {trialDaysLeft, homeHighlights, dismissHighlight, runHighlight} = useWhatsNewHighlights()
</script>

<style scoped>
.home-highlights__grid {
  display: grid;
  gap: 8px;
  margin-top: 6px;
}

.home-highlights__card {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 10px 12px;
  border-radius: 12px;
  background: rgba(var(--v-theme-primary), 0.08);
}

.home-highlights__text {
  flex: 1 1 auto;
  min-width: 0;
}
</style>
