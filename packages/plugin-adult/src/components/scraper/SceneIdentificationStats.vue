<template>
  <section class="scene-stats">
    <div class="d-flex align-center mb-3">
      <div class="text-subtitle-1 font-weight-medium flex-grow-1">
        {{ t('settings_labels.tools.scene_stats.title') }}
      </div>
      <v-btn
        icon="mdi-refresh"
        size="small"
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
      <div class="scene-stats__bar" role="img" :aria-label="coverageLabel">
        <span
          v-for="segment in segments"
          :key="segment.key"
          class="scene-stats__segment"
          :class="`scene-stats__segment--${segment.key}`"
          :style="{width: `${segment.percent}%`}"
        />
      </div>
      <div class="scene-stats__legend">
        <span v-for="segment in segments" :key="segment.key" class="scene-stats__legend-item">
          <span class="scene-stats__dot" :class="`scene-stats__segment--${segment.key}`"/>
          {{ t(`settings_labels.tools.scene_stats.${segment.key}`) }} · {{ segment.count }}
        </span>
      </div>

      <div class="text-body-2 text-medium-emphasis mt-4 mb-2">
        {{ t('settings_labels.tools.scene_stats.methods') }}
      </div>
      <div class="d-flex flex-wrap ga-2">
        <v-chip v-for="method in methods" :key="method.key" size="small" variant="tonal">
          {{ t(`settings_labels.tools.scene_stats.method_${method.key}`) }} · {{ method.count }}
        </v-chip>
      </div>

      <template v-if="bars.some((bar) => bar.total > 0)">
        <div class="text-body-2 text-medium-emphasis mt-4 mb-1">
          {{ t('settings_labels.tools.scene_stats.confidence') }}
        </div>
        <div class="text-caption text-medium-emphasis mb-2">
          {{ t('settings_labels.tools.scene_stats.confidence_hint') }}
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
      </template>

      <div v-if="stats.lastCheckedAt" class="text-caption text-medium-emphasis mt-4">
        {{ t('settings_labels.tools.scene_stats.last_checked', {date: formatDate(stats.lastCheckedAt)}) }}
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
  return Number.isNaN(date.getTime()) ? value : date.toLocaleString()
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
.scene-stats__bar {
  display: flex;
  height: 10px;
  overflow: hidden;
  border-radius: 5px;
  background: rgba(var(--v-theme-on-surface), 0.08);
}

.scene-stats__segment--matched { background: rgb(var(--v-theme-success)); }
.scene-stats__segment--notFound { background: rgb(var(--v-theme-warning)); }
.scene-stats__segment--unchecked { background: rgba(var(--v-theme-on-surface), 0.25); }

.scene-stats__legend {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 16px;
  margin-top: 8px;
  font-size: 12px;
}

.scene-stats__legend-item {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}

.scene-stats__dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
}

.scene-stats__histogram {
  display: flex;
  align-items: flex-end;
  gap: 8px;
  max-width: 28rem;
}

.scene-stats__column {
  display: flex;
  flex: 1;
  flex-direction: column;
  align-items: center;
  gap: 4px;
}

.scene-stats__track {
  display: flex;
  align-items: flex-end;
  width: 100%;
  height: 64px;
  border-radius: 6px;
  background: rgba(var(--v-theme-on-surface), 0.06);
}

.scene-stats__fill {
  width: 100%;
  border-radius: 6px;
  background: rgb(var(--v-theme-primary));
}

.scene-stats__count,
.scene-stats__label {
  font-size: 11px;
  color: rgba(var(--v-theme-on-surface), 0.65);
}
</style>
