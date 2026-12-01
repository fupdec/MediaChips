<template>
  <section class="scene-stats">
    <div class="scene-stats__head">
      <div class="text-subtitle-1 font-weight-medium">
        {{ t('settings_labels.tools.scene_stats.title') }}
      </div>
      <span v-if="stats?.lastCheckedAt" class="scene-stats__last">
        {{ t('settings_labels.tools.scene_stats.last_checked', {date: formatDate(stats.lastCheckedAt)}) }}
      </span>
      <v-btn
        class="scene-stats__refresh"
        icon="mdi-refresh"
        size="x-small"
        variant="text"
        :loading="loading"
        :aria-label="t('settings_labels.tools.scene_stats.refresh')"
        @click="refresh"
      />
    </div>

    <div v-if="!stats || !hasAnyLookups(stats)" class="text-body-2 text-medium-emphasis">
      {{ t('settings_labels.tools.scene_stats.empty') }}
    </div>

    <template v-else>
      <div class="scene-stats__tiles">
        <div
          v-for="segment in segments"
          :key="segment.key"
          class="scene-stats__tile"
          :class="`scene-stats__tile--${segment.key}`"
        >
          <span class="scene-stats__number">{{ segment.count }}</span>
          <span class="scene-stats__caption">
            {{ t(`settings_labels.tools.scene_stats.${segment.key}`) }}
          </span>
        </div>
      </div>

      <div class="scene-stats__bar" role="img" :aria-label="coverageLabel">
        <span
          v-for="segment in segments"
          :key="segment.key"
          class="scene-stats__segment"
          :class="`scene-stats__segment--${segment.key}`"
          :style="{width: `${segment.percent}%`, minWidth: segment.count > 0 ? '3px' : undefined}"
        />
      </div>

      <div class="scene-stats__details">
        <div v-if="methods.length">
          <div class="scene-stats__subtitle">
            {{ t('settings_labels.tools.scene_stats.methods') }}
          </div>
          <div class="d-flex flex-wrap ga-1">
            <v-chip v-for="method in methods" :key="method.key" size="small" variant="tonal">
              {{ t(`settings_labels.tools.scene_stats.method_${method.key}`) }}
              <span class="scene-stats__chip-count">{{ method.count }}</span>
            </v-chip>
          </div>
        </div>

        <div v-if="bars.some((bar) => bar.total > 0)">
          <div
            class="scene-stats__subtitle"
            v-tooltip:top="t('settings_labels.tools.scene_stats.confidence_hint')"
          >
            {{ t('settings_labels.tools.scene_stats.confidence') }}
            <v-icon size="14" class="ml-1">mdi-information-outline</v-icon>
          </div>
          <div class="scene-stats__histogram">
            <div v-for="bar in bars" :key="bar.label" class="scene-stats__column">
              <span class="scene-stats__count">{{ bar.total || '' }}</span>
              <div class="scene-stats__track">
                <div
                  class="scene-stats__fill"
                  :style="{height: `${bar.height}%`}"
                  :title="`${t('settings_labels.tools.scene_stats.method_search')}: ${bar.search} · ${t('settings_labels.tools.scene_stats.method_review')}: ${bar.review}`"
                />
              </div>
              <span class="scene-stats__label">{{ bar.label }}</span>
            </div>
          </div>
        </div>
      </div>
    </template>
  </section>
</template>

<script setup lang="ts">
import {computed, onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {typedApi} from '@/services/typedApi'
import type {SceneIdentificationStats} from '../../../../../shared/sceneIdentification'
import {
  buildConfidenceBars,
  buildCoverageSegments,
  hasAnyLookups,
} from '../../utils/sceneIdentificationStats'

const props = defineProps<{ mediaTypeId?: number | null }>()

const {t} = useI18n()
const stats = ref<SceneIdentificationStats | null>(null)
const loading = ref(false)

const segments = computed(() => (stats.value ? buildCoverageSegments(stats.value) : []))
const bars = computed(() => (stats.value ? buildConfidenceBars(stats.value) : []))
const methods = computed(() => (stats.value
  ? (['oshash', 'search', 'review', 'manual'] as const)
    .map((key) => ({key, count: stats.value!.byMethod[key]}))
    .filter((method) => method.count > 0)
  : []))
const coverageLabel = computed(() => segments.value
  .map((segment) => `${t(`settings_labels.tools.scene_stats.${segment.key}`)} ${segment.count}`)
  .join(', '))

function formatDate(value: string): string {
  const date = new Date(value)
  return Number.isNaN(date.getTime())
    ? value
    : date.toLocaleString(undefined, {dateStyle: 'medium', timeStyle: 'short'})
}

async function refresh() {
  loading.value = true
  try {
    const {data} = await typedApi.getSceneIdentificationStats(
      props.mediaTypeId ? {mediaTypeId: props.mediaTypeId} : {},
    )
    stats.value = data as SceneIdentificationStats
  } catch {
    // Plugin off or server unavailable: the block just shows the empty state.
    stats.value = null
  } finally {
    loading.value = false
  }
}

watch(() => props.mediaTypeId, refresh)
onMounted(refresh)
defineExpose({refresh})
</script>

<style scoped>
.scene-stats__head {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 12px;
}

.scene-stats__last {
  margin-left: auto;
  font-size: 12px;
  color: rgba(var(--v-theme-on-surface), 0.55);
}

.scene-stats__last + .scene-stats__refresh {
  margin-left: 0;
}

.scene-stats__refresh {
  margin-left: auto;
}

.scene-stats__tiles {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px;
  margin-bottom: 10px;
}

.scene-stats__tile {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 8px 12px;
  border-radius: 12px;
  background: rgba(var(--tile-color), 0.12);
}

.scene-stats__tile--matched { --tile-color: var(--v-theme-success); }
.scene-stats__tile--notFound { --tile-color: var(--v-theme-warning); }
.scene-stats__tile--unchecked { --tile-color: var(--v-theme-on-surface); }

.scene-stats__tile--unchecked {
  background: rgba(var(--v-theme-on-surface), 0.06);
}

.scene-stats__number {
  font-size: 20px;
  font-weight: 700;
  line-height: 1.1;
  color: rgb(var(--tile-color));
  font-variant-numeric: tabular-nums;
}

.scene-stats__tile--unchecked .scene-stats__number {
  color: rgba(var(--v-theme-on-surface), 0.85);
}

.scene-stats__caption {
  font-size: 12px;
  color: rgba(var(--v-theme-on-surface), 0.65);
}

.scene-stats__bar {
  display: flex;
  height: 6px;
  overflow: hidden;
  border-radius: 3px;
  background: rgba(var(--v-theme-on-surface), 0.08);
}

.scene-stats__segment--matched { background: rgb(var(--v-theme-success)); }
.scene-stats__segment--notFound { background: rgb(var(--v-theme-warning)); }
.scene-stats__segment--unchecked { background: transparent; }

.scene-stats__details {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(14rem, 1fr));
  gap: 16px 24px;
  margin-top: 14px;
}

.scene-stats__subtitle {
  margin-bottom: 6px;
  font-size: 12px;
  color: rgba(var(--v-theme-on-surface), 0.6);
}

.scene-stats__chip-count {
  margin-left: 6px;
  font-weight: 700;
}

.scene-stats__histogram {
  display: flex;
  align-items: flex-end;
  gap: 6px;
  max-width: 16rem;
}

.scene-stats__column {
  display: flex;
  flex: 1;
  flex-direction: column;
  align-items: center;
  gap: 2px;
}

.scene-stats__track {
  display: flex;
  align-items: flex-end;
  width: 100%;
  height: 36px;
  border-radius: 4px;
  background: rgba(var(--v-theme-on-surface), 0.06);
}

.scene-stats__fill {
  width: 100%;
  border-radius: 4px;
  background: rgb(var(--v-theme-primary));
}

.scene-stats__count,
.scene-stats__label {
  font-size: 10px;
  line-height: 1.2;
  color: rgba(var(--v-theme-on-surface), 0.6);
  font-variant-numeric: tabular-nums;
}

.scene-stats__count {
  min-height: 12px;
}
</style>
