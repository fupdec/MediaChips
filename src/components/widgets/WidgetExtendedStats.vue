<template>
  <section class="widget-extended-stats mb-6">
    <div class="d-flex align-center justify-space-between mb-3">
      <div class="d-flex align-center text-h6 min-width-0">
        <v-icon class="mr-2 flex-shrink-0" size="24">mdi-chart-box-outline</v-icon>
        <span class="text-truncate">{{ t('home.widgets.extended_stats_title') }}</span>
      </div>

      <v-btn
        v-tooltip:top="collapsed
          ? t('home.widgets.extended_stats_expand')
          : t('home.widgets.extended_stats_collapse')"
        @click="toggleCollapsed"
        :aria-label="collapsed
          ? t('home.widgets.extended_stats_expand')
          : t('home.widgets.extended_stats_collapse')"
        icon
        size="small"
        variant="text"
        color="primary"
      >
        <v-icon>{{ collapsed ? 'mdi-chevron-down' : 'mdi-chevron-up' }}</v-icon>
      </v-btn>
    </div>

    <v-expand-transition>
      <v-card
        v-show="!collapsed"
        variant="outlined"
        rounded="lg"
        class="widget-extended-stats__card home-widget-surface"
      >
        <div class="widget-extended-stats__stats">
          <template v-if="loading">
            <div
              v-for="index in 6"
              :key="`ext-skel-${index}`"
              class="widget-extended-stats__stat widget-extended-stats__stat--skel"
              aria-hidden="true"
            >
              <v-skeleton-loader type="heading" width="60%"/>
            </div>
          </template>
          <template v-else>
            <div v-for="item in summaryCards" :key="item.id" class="widget-extended-stats__stat">
              <span class="widget-extended-stats__stat-icon">
                <v-icon size="18">{{ item.icon }}</v-icon>
              </span>
              <div class="min-width-0">
                <div class="widget-extended-stats__value">{{ item.value }}</div>
                <div class="widget-extended-stats__label text-truncate" :title="item.label">{{ item.label }}</div>
              </div>
            </div>
          </template>
        </div>

        <template v-if="!loading && (stats.byType.length || stats.largestFiles.length)">
          <v-divider/>

          <div class="widget-extended-stats__body">
            <div v-if="stats.byType.length" class="widget-extended-stats__types">
              <div class="widget-extended-stats__heading">{{ t('home.widgets.extended_stats_by_type') }}</div>
              <ol class="widget-extended-stats__ranking">
                <li v-for="(typeRow, index) in stats.byType" :key="typeRow.mediaTypeId">
                  <div class="widget-extended-stats__rank-head">
                    <v-icon size="16" color="primary" class="widget-extended-stats__rank-icon">
                      mdi-{{ typeRow.icon || 'file' }}
                    </v-icon>
                    <span class="widget-extended-stats__rank-name text-truncate">{{ formatTypeName(typeRow) }}</span>
                    <span class="widget-extended-stats__rank-size">{{ typeRow.count }}</span>
                  </div>
                  <span class="widget-extended-stats__rank-track">
                    <span class="widget-extended-stats__rank-fill" :style="{width: `${typeRatios[index] * 100}%`}"/>
                  </span>
                </li>
              </ol>
            </div>

            <div v-if="stats.largestFiles.length" class="widget-extended-stats__files">
              <div class="widget-extended-stats__heading">{{ t('home.widgets.extended_stats_largest') }}</div>
              <ol class="widget-extended-stats__ranking">
                <li v-for="(file, index) in stats.largestFiles" :key="file.id">
                  <div class="widget-extended-stats__rank-head">
                    <span class="widget-extended-stats__rank-index">{{ index + 1 }}</span>
                    <span class="widget-extended-stats__rank-name text-truncate" :title="file.name || file.basename">
                      {{ file.name || file.basename }}
                    </span>
                    <span class="widget-extended-stats__rank-size">{{ formatFilesize(file.filesize ?? 0) }}</span>
                  </div>
                  <span class="widget-extended-stats__rank-track">
                    <span class="widget-extended-stats__rank-fill" :style="{width: `${fileRatios[index] * 100}%`}"/>
                  </span>
                </li>
              </ol>
            </div>
          </div>
        </template>

        <div
          v-else-if="loading"
          class="widget-extended-stats__skeleton-lists"
          aria-hidden="true"
        >
          <v-skeleton-loader type="paragraph"/>
        </div>
      </v-card>
    </v-expand-transition>
  </section>
</template>

<script setup lang="ts">
import {computed, onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {typedApi} from '@/services/typedApi'
import {useAppStore} from '@/stores/app'
import {useSettingsStore} from '@/stores/settings'
import {getMediaTypeName} from '@/utils/mediaTypeI18n'
import {
  parseHomeWidgetsConfig,
  setHomeWidgetCollapsed,
} from '@/utils/homeWidgets'
import {getReadableFileSize} from '@/services/formatUtils'
import {setOption} from '@/services/settingsService'
import type { ExtendedStats, ExtendedStatsByType } from '@/types/widgets'
import { emptyExtendedStatsUi, toExtendedStatsUi } from '@/types/widgets'

const {t} = useI18n()
const appStore = useAppStore()
const settingsStore = useSettingsStore()

const stats = ref<ExtendedStats>(emptyExtendedStatsUi())
const collapsed = ref(false)
const loading = ref(true)

const summaryCards = computed(() => {
  const total = stats.value.total || 0
  const percent = (count: number) => total ? `${Math.round((count / total) * 100)}%` : '0%'

  return [
    {
      id: 'rating',
      icon: 'mdi-star-outline',
      label: t('home.widgets.extended_stats_avg_rating'),
      value: stats.value.averageRating > 0
        ? stats.value.averageRating.toFixed(1)
        : '—',
    },
    {
      id: 'tags',
      icon: 'mdi-tag-outline',
      label: t('home.widgets.extended_stats_with_tags'),
      value: percent(stats.value.withTags),
    },
    {
      id: 'rated',
      icon: 'mdi-star-check-outline',
      label: t('home.widgets.extended_stats_rated'),
      value: percent(stats.value.rated),
    },
    {
      id: 'favorites',
      icon: 'mdi-heart-outline',
      label: t('home.widgets.extended_stats_favorites'),
      value: percent(stats.value.favorites),
    },
    {
      id: 'week',
      icon: 'mdi-calendar-week',
      label: t('home.widgets.extended_stats_added_week'),
      value: String(stats.value.addedLast7Days),
    },
    {
      id: 'month',
      icon: 'mdi-calendar-month',
      label: t('home.widgets.extended_stats_added_month'),
      value: String(stats.value.addedLast30Days),
    },
  ]
})

/** Bar length of each largest file relative to the biggest one. */
const typeRatios = computed(() => {
  const counts = stats.value.byType.map((row) => Number(row.count) || 0)
  const max = Math.max(0, ...counts)
  return counts.map((count) => (max > 0 ? count / max : 0))
})
const fileRatios = computed(() => {
  const sizes = stats.value.largestFiles.map((file) => Number(file.filesize) || 0)
  const max = Math.max(0, ...sizes)
  return sizes.map((size) => (max > 0 ? size / max : 0))
})

function syncCollapsedState() {
  const config = parseHomeWidgetsConfig(settingsStore.home_widgets_config)
  collapsed.value = config.collapsed.extendedStats === true
}

function formatTypeName(typeRow: ExtendedStatsByType) {
  const mediaType = appStore.mediaTypes.find((item) => item.id === Number(typeRow.mediaTypeId))
  return getMediaTypeName(mediaType, t) || typeRow.name || ''
}

function formatFilesize(bytes: number) {
  return getReadableFileSize(bytes)
}

async function toggleCollapsed() {
  const nextCollapsed = !collapsed.value
  collapsed.value = nextCollapsed

  const serialized = setHomeWidgetCollapsed(
    settingsStore.home_widgets_config,
    'extendedStats',
    nextCollapsed,
  )
  settingsStore.home_widgets_config = serialized
  await setOption(serialized, 'home_widgets_config')
}

async function loadStats() {
  loading.value = true
  try {
    const response = await typedApi.getHomeExtendedStats()
    stats.value = toExtendedStatsUi(response.data)
  } catch (error) {
    console.error(error)
  } finally {
    loading.value = false
  }
}

watch(
  () => settingsStore.home_widgets_config,
  () => syncCollapsedState(),
)

onMounted(() => {
  syncCollapsedState()
  loadStats()
})
</script>

<style lang="scss" scoped>
.widget-extended-stats {
  &__card {
    border-color: rgba(var(--v-theme-on-surface), 0.12);
    container-type: inline-size;
  }

  // Six tiles always split evenly: 2 x 3, 3 x 2 or one row of 6, depending on the card width.
  &__stats {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
    padding: 14px;

    @container (min-width: 520px) {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }

    @container (min-width: 1100px) {
      grid-template-columns: repeat(6, minmax(0, 1fr));
    }
  }

  &__stat {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
    min-height: 56px;
    padding: 10px 12px;
    border-radius: 10px;
    background: rgba(var(--v-theme-on-surface), 0.04);

    &--skel :deep(.v-skeleton-loader) {
      background: transparent !important;
      width: 100%;
    }
  }

  &__stat-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: 0 0 36px;
    width: 36px;
    height: 36px;
    border-radius: 50%;
    color: rgb(var(--v-theme-primary));
    background: rgba(var(--v-theme-primary), 0.12);
  }

  &__value {
    font-size: 1.5rem;
    font-weight: 600;
    line-height: 1.2;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  &__label {
    font-size: 12px;
    line-height: 1.3;
    color: rgba(var(--v-theme-on-surface), 0.7);
  }

  &__body {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(320px, 1fr));
    align-items: start;
    gap: 16px 40px;
    padding: 16px;
  }

  &__types,
  &__files {
    min-width: 0;
  }

  &__heading {
    margin-bottom: 10px;
    font-size: 11px;
    font-weight: 600;
    line-height: 1.2;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: rgba(var(--v-theme-on-surface), 0.6);
  }

  &__ranking {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  &__rank-head {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    font-size: 13px;
    line-height: 1.3;
  }

  &__rank-index {
    flex: 0 0 18px;
    font-size: 11px;
    text-align: right;
    color: rgba(var(--v-theme-on-surface), 0.5);
    font-variant-numeric: tabular-nums;
  }

  &__rank-icon {
    flex: 0 0 18px;
  }

  &__rank-name {
    flex: 1 1 auto;
    min-width: 0;
  }

  &__rank-size {
    flex: 0 0 auto;
    font-weight: 600;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  &__rank-track {
    display: block;
    height: 4px;
    margin: 4px 0 0 26px;
    border-radius: 2px;
    background: rgba(var(--v-theme-on-surface), 0.08);
    overflow: hidden;
  }

  &__rank-fill {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: rgb(var(--v-theme-primary));
  }

  &__skeleton-lists {
    padding: 16px;

    :deep(.v-skeleton-loader) {
      background: transparent !important;
    }
  }
}
</style>
