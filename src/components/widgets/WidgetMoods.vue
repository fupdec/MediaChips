<template>
  <section class="widget-moods mb-6">
    <div class="d-flex align-center mb-3">
      <div class="d-flex align-center text-h6 min-width-0">
        <v-icon class="mr-2 flex-shrink-0" size="24">mdi-emoticon-outline</v-icon>
        <span class="text-truncate">{{ t('home.widgets.moods') }}</span>
        <v-icon
          v-tooltip:top="t('home.widgets.moods_hint')"
          class="ml-1 flex-shrink-0 text-medium-emphasis"
          size="18"
          tabindex="0"
          role="img"
          :aria-label="t('home.widgets.moods_hint')"
        >
          mdi-information-outline
        </v-icon>
      </div>
    </div>

    <div class="widget-moods__grid">
      <button
        v-for="mood in MOOD_PRESETS"
        :key="mood.id"
        type="button"
        class="widget-moods__tile home-widget-surface"
        @click="openMood(mood)"
      >
        <span class="widget-moods__icon">
          <v-icon size="20">{{ mood.icon }}</v-icon>
        </span>
        <span class="widget-moods__text">
          <span class="widget-moods__title">{{ t(`home.widgets.mood_${mood.id}`) }}</span>
          <span class="widget-moods__hint">{{ t(`home.widgets.mood_${mood.id}_hint`) }}</span>
        </span>
        <v-icon class="widget-moods__arrow" size="18">mdi-chevron-right</v-icon>
      </button>
    </div>
  </section>
</template>

<script setup lang="ts">
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {useOpenMediaList} from '@/utils/openMediaList'
import {isVideoMediaType} from '@/utils/mediaType'
import {MOOD_PRESETS, buildMoodFilters, type MoodPreset} from '@/utils/moods'

const {t} = useI18n()
const appStore = useAppStore()
const {openMediaList} = useOpenMediaList()

function openMood(mood: MoodPreset) {
  // Moods are about duration and watching, so they live in the video library.
  const videoType = appStore.mediaTypes.find((mediaType) => isVideoMediaType(mediaType) && !mediaType.hidden)
  void openMediaList({
    mediaTypeId: videoType?.id,
    filters: buildMoodFilters(mood),
    sortBy: mood.sortBy,
    sortDir: mood.sortDir,
  })
}
</script>

<style lang="scss" scoped>
.widget-moods {
  &__grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 10px;
  }

  &__tile {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
    padding: 12px;
    border: 1px solid rgba(var(--v-theme-on-surface), 0.12);
    border-radius: 8px;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition: border-color 180ms ease, background-color 180ms ease;

    &:hover {
      border-color: rgb(var(--v-theme-primary));
      background: rgba(var(--v-theme-primary), 0.04);
    }

    &:focus-visible {
      outline: 2px solid rgb(var(--v-theme-primary));
      outline-offset: 2px;
    }

    &:hover .widget-moods__arrow {
      transform: translateX(2px);
      color: rgb(var(--v-theme-primary));
    }
  }

  &__icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: 0 0 40px;
    width: 40px;
    height: 40px;
    border-radius: 50%;
    color: rgb(var(--v-theme-primary));
    background: rgba(var(--v-theme-primary), 0.12);
  }

  &__text {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  &__title {
    overflow: hidden;
    font-size: 14px;
    font-weight: 600;
    line-height: 1.3;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  &__hint {
    overflow: hidden;
    font-size: 12px;
    line-height: 1.3;
    color: rgba(var(--v-theme-on-surface), 0.6);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  &__arrow {
    flex: 0 0 auto;
    color: rgba(var(--v-theme-on-surface), 0.4);
    transition: transform 180ms ease, color 180ms ease;
  }
}
</style>
