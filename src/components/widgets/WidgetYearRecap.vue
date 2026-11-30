<template>
  <section v-if="state !== 'empty'" class="widget-year-recap mb-6">
    <div class="d-flex align-center justify-space-between mb-3">
      <div class="d-flex align-center text-h6 min-width-0">
        <v-icon class="mr-2 flex-shrink-0" size="24">mdi-trophy-outline</v-icon>
        <span class="text-truncate">{{ t('home.widgets.year_recap') }}</span>
        <v-icon
          v-tooltip:top="t('home.widgets.year_recap_hint')"
          class="ml-1 flex-shrink-0 text-medium-emphasis"
          size="18"
          tabindex="0"
          role="img"
          :aria-label="t('home.widgets.year_recap_hint')"
        >
          mdi-information-outline
        </v-icon>
      </div>

      <v-btn-toggle
        v-if="recap && recap.years.length > 1"
        :model-value="year"
        @update:model-value="selectYear"
        density="compact"
        color="primary"
        variant="outlined"
        divided
        mandatory
        rounded="lg"
        class="flex-shrink-0"
      >
        <v-btn
          v-for="item in visibleYears"
          :key="item"
          :value="item"
          size="small"
          class="widget-year-recap__year"
        >
          {{ item }}
        </v-btn>
      </v-btn-toggle>
      <span v-else-if="recap" class="text-subtitle-1 text-medium-emphasis">{{ recap.year }}</span>
    </div>

    <v-card
      variant="outlined"
      rounded="lg"
      class="widget-year-recap__card home-widget-surface"
      :class="{'widget-year-recap__card--busy': loading && recap}"
    >
      <template v-if="recap">
        <div class="widget-year-recap__stats">
          <div v-for="stat in stats" :key="stat.id" class="widget-year-recap__stat">
            <span class="widget-year-recap__stat-icon">
              <v-icon size="18">{{ stat.icon }}</v-icon>
            </span>
            <div class="min-width-0">
              <div class="widget-year-recap__value">
                <span>{{ stat.value }}</span>
                <span v-if="stat.note" class="widget-year-recap__note">{{ stat.note }}</span>
              </div>
              <div class="widget-year-recap__label text-truncate" :title="stat.label">{{ stat.label }}</div>
            </div>
          </div>
        </div>

        <v-divider/>

        <div class="widget-year-recap__body">
          <div class="widget-year-recap__chart">
            <div class="widget-year-recap__heading">{{ t('home.widgets.year_recap_by_month') }}</div>
            <div class="widget-year-recap__bars" role="img" :aria-label="chartAriaLabel">
              <div
                v-for="(ratio, index) in barRatios"
                :key="index"
                class="widget-year-recap__bar-col"
                :class="{'widget-year-recap__bar-col--top': index + 1 === recap.busiestMonth}"
                :title="`${monthName(index + 1)}: ${formatNumber(recap.openedByMonth[index])}`"
                tabindex="0"
              >
                <span class="widget-year-recap__bar-value">{{ formatNumber(recap.openedByMonth[index]) }}</span>
                <div
                  class="widget-year-recap__bar"
                  :class="{
                    'widget-year-recap__bar--top': index + 1 === recap.busiestMonth,
                    'widget-year-recap__bar--empty': ratio === 0,
                  }"
                  :style="ratio > 0 ? {'--bar-ratio': Math.max(ratio, 0.04)} : undefined"
                />
              </div>
            </div>
            <div class="widget-year-recap__months" aria-hidden="true">
              <span
                v-for="month in 12"
                :key="month"
                :class="{'widget-year-recap__month--top': month === recap.busiestMonth}"
              >
                {{ monthShort(month) }}
              </span>
            </div>

            <ul v-if="recap.busiestMonth || recap.busiestDay" class="widget-year-recap__facts">
              <li v-if="recap.busiestMonth">
                <v-icon size="16">mdi-calendar-star</v-icon>
                <span>{{ t('home.widgets.year_recap_busiest_month', {month: monthName(recap.busiestMonth)}) }}</span>
              </li>
              <li v-if="recap.busiestDay">
                <v-icon size="16">mdi-fire</v-icon>
                <span>
                  {{
                    t('home.widgets.year_recap_busiest_day', {
                      day: dayLabel(recap.busiestDay.day),
                      count: formatNumber(recap.busiestDay.count),
                    })
                  }}
                </span>
              </li>
            </ul>
          </div>

          <div v-if="recap.topTags.length" class="widget-year-recap__tags">
            <div class="widget-year-recap__heading">{{ t('home.widgets.year_recap_top_tags') }}</div>
            <ol class="widget-year-recap__ranking">
              <li v-for="(tag, index) in recap.topTags" :key="tag.id">
                <button
                  type="button"
                  class="widget-year-recap__rank"
                  :disabled="!tag.metaId"
                  @click="openTag(tag)"
                >
                  <span class="widget-year-recap__rank-head">
                    <span class="widget-year-recap__rank-index">{{ index + 1 }}</span>
                    <v-icon size="10" :color="tag.color || 'primary'">mdi-circle</v-icon>
                    <span class="widget-year-recap__rank-name text-truncate">{{ tag.name }}</span>
                    <span class="widget-year-recap__rank-count">{{ formatNumber(tag.count) }}</span>
                  </span>
                  <span class="widget-year-recap__rank-track">
                    <span class="widget-year-recap__rank-fill" :style="{width: `${tagRatios[index] * 100}%`}"/>
                  </span>
                </button>
              </li>
            </ol>
          </div>
        </div>

        <template v-if="recap.topMedia.length">
          <v-divider/>
          <div class="widget-year-recap__media">
            <div class="widget-year-recap__heading">{{ t('home.widgets.year_recap_top_media') }}</div>
            <!-- One row of whole cards: whatever does not fit the width wraps into a zero-height row and is clipped. -->
            <div class="widget-year-recap__media-row">
              <WidgetMediaCard
                v-for="item in recap.topMedia"
                :key="item.id"
                :item="item"
                :thumb="(item as HomeMediaItem).thumb"
                variant="views"
                @click="emit('open-media', item)"
              />
            </div>
          </div>
        </template>
      </template>

      <div v-else class="widget-year-recap__skeleton" aria-hidden="true">
        <v-skeleton-loader type="heading" width="40%"/>
        <v-skeleton-loader type="paragraph"/>
      </div>
    </v-card>
  </section>
</template>

<script setup lang="ts">
import {computed, onMounted, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import {useRouter} from 'vue-router'
import {typedApi} from '@/services/typedApi'
import {getReadableFileSize} from '@/services/formatUtils'
import {useAppStore} from '@/stores/app'
import {useSettingsStore} from '@/stores/settings'
import {loadHomeMediaThumbs} from '@/utils/homeMediaThumbs'
import {getDefaultMediaTypeId} from '@/utils/mediaType'
import {recapBarRatios, recapDayLabel, recapIntlLocale, recapMonthName, splitRecapDuration} from '@/utils/yearRecap'
import WidgetMediaCard from '@/components/widgets/WidgetMediaCard.vue'
import type {HomeMediaItem, YearRecapResponse, YearRecapTag} from '@/types/widgets'
import type {MediaItem} from '@/types/stores'

const emit = defineEmits<{'open-media': [item: MediaItem]}>()

const {t} = useI18n()
const router = useRouter()
const appStore = useAppStore()
const settingsStore = useSettingsStore()

const recap = ref<YearRecapResponse | null>(null)
const year = ref<number | undefined>(undefined)
const loading = ref(true)
/** `empty` hides the widget: no data at all, or the first request failed. */
const state = ref<'loading' | 'ready' | 'empty'>('loading')
let generation = 0

/** The picker shows the latest years only; older ones would not fit the header. */
const visibleYears = computed(() => (recap.value?.years ?? []).slice(0, 5).reverse())

const tagRatios = computed(() => recapBarRatios((recap.value?.topTags ?? []).map((tag) => tag.count)))
const barRatios = computed(() => recapBarRatios(recap.value?.openedByMonth ?? []))

const intlLocale = computed(() => recapIntlLocale(settingsStore.locale))
const monthName = (month: number) => recapMonthName(month, settingsStore.locale)
const dayLabel = (day: string) => recapDayLabel(day, settingsStore.locale)
const monthShort = (month: number) => new Intl.DateTimeFormat(intlLocale.value, {month: 'narrow'})
  .format(new Date(2024, month - 1, 1))
const formatNumber = (value: number) => new Intl.NumberFormat(intlLocale.value).format(value)

const chartAriaLabel = computed(() => {
  const data = recap.value
  if (!data) return ''
  return `${t('home.widgets.year_recap_by_month')}: ${data.openedByMonth
    .map((count, index) => `${monthName(index + 1)} ${formatNumber(count)}`)
    .join(', ')}`
})

const stats = computed(() => {
  const data = recap.value
  if (!data) return []
  const duration = splitRecapDuration(data.openedSeconds)
  const watched = duration.hours
    ? t('home.widgets.year_recap_hours', {n: duration.hours})
    : t('home.widgets.year_recap_minutes', {n: duration.minutes})
  return [
    {id: 'opened', icon: 'mdi-eye-outline', value: formatNumber(data.opened), label: t('home.widgets.year_recap_opened'), note: ''},
    {id: 'watched', icon: 'mdi-timer-outline', value: watched, label: t('home.widgets.year_recap_watched'), note: ''},
    {
      id: 'added',
      icon: 'mdi-plus-box-outline',
      value: formatNumber(data.added),
      label: t('home.widgets.year_recap_added'),
      note: data.addedBytes > 0 ? getReadableFileSize(data.addedBytes) : '',
    },
    {id: 'tags', icon: 'mdi-tag-plus-outline', value: formatNumber(data.newTags), label: t('home.widgets.year_recap_new_tags'), note: ''},
  ]
})

async function load(target?: number) {
  const current = ++generation
  loading.value = true
  try {
    const response = await typedApi.getHomeYearRecap(target ? {year: target} : {})
    const data = response.data
    await loadHomeMediaThumbs(data.topMedia as HomeMediaItem[], appStore.mediaTypes, appStore.mediaPath)
    if (current !== generation) return
    recap.value = data
    year.value = data.year
    state.value = data.years.length ? 'ready' : 'empty'
  } catch (error) {
    if (current !== generation) return
    console.error(error)
    // Keep what is already shown if a year switch fails; hide only when there is nothing to show.
    if (!recap.value) state.value = 'empty'
  } finally {
    if (current === generation) loading.value = false
  }
}

function selectYear(value: number) {
  if (value && value !== year.value) void load(value)
}

function openTag(tag: YearRecapTag) {
  if (!tag.metaId) return
  void router.push(`/tag?metaId=${tag.metaId}&tagId=${tag.id}&mediaTypeId=${getDefaultMediaTypeId(appStore.mediaTypes)}`)
}

onMounted(() => void load())
</script>

<style lang="scss" scoped>
.widget-year-recap {
  &__card {
    border-color: rgba(var(--v-theme-on-surface), 0.12);
    transition: opacity 160ms ease;

    &--busy {
      opacity: 0.6;
    }
  }

  &__year {
    min-width: 56px;
    font-variant-numeric: tabular-nums;
  }

  &__skeleton {
    padding: 16px;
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

  &__stats {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(190px, 1fr));
    gap: 10px;
    padding: 14px;
  }

  &__stat {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
    padding: 10px 12px;
    border-radius: 10px;
    background: rgba(var(--v-theme-on-surface), 0.04);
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

  // Every tile is two lines (value, label); an extra figure such as the size goes inline after the value.
  &__value {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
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

  &__note {
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: 12px;
    font-weight: 400;
    color: rgba(var(--v-theme-on-surface), 0.55);
  }

  // Two equal columns (chart | ranking); they stack once a column would get narrower than 320px.
  &__body {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(320px, 1fr));
    gap: 24px 40px;
    padding: 16px;
  }

  &__chart,
  &__tags {
    min-width: 0;
  }

  &__chart {
    display: flex;
    flex-direction: column;
  }

  &__ranking {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  &__rank {
    display: block;
    width: 100%;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;

    &:disabled {
      cursor: default;
    }

    &:hover:not(:disabled) .widget-year-recap__rank-name {
      color: rgb(var(--v-theme-primary));
    }

    &:focus-visible {
      outline: 2px solid rgb(var(--v-theme-primary));
      outline-offset: 2px;
      border-radius: 4px;
    }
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

  &__rank-name {
    flex: 1 1 auto;
    min-width: 0;
    transition: color 160ms ease;
  }

  &__rank-count {
    flex: 0 0 auto;
    font-weight: 600;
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
    transition: width 300ms ease;
  }

  &__bars {
    display: flex;
    align-items: flex-end;
    gap: 6px;
    flex: 1 1 auto;
    min-height: 120px;
    border-bottom: 1px solid rgba(var(--v-theme-on-surface), 0.14);
  }

  &__bar-col {
    flex: 1 1 0;
    min-width: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    align-items: stretch;
    outline: none;

    &:hover .widget-year-recap__bar:not(.widget-year-recap__bar--top) {
      background: rgba(var(--v-theme-primary), 0.7);
    }
  }

  // The value label sits right above its bar: only the busiest month shows it always, others on hover / focus.
  &__bar-value {
    flex: 0 0 auto;
    height: 18px;
    font-size: 11px;
    line-height: 18px;
    text-align: center;
    white-space: nowrap;
    opacity: 0;
    color: rgba(var(--v-theme-on-surface), 0.75);
    font-variant-numeric: tabular-nums;
    transition: opacity 160ms ease;
  }

  &__bar-col:hover &__bar-value,
  &__bar-col:focus-visible &__bar-value {
    opacity: 1;
  }

  &__bar-col--top &__bar-value {
    opacity: 1;
    font-weight: 700;
    color: rgb(var(--v-theme-primary));
  }

  &__bar {
    width: 100%;
    height: calc((100% - 18px) * var(--bar-ratio, 0));
    border-radius: 4px 4px 0 0;
    background: rgba(var(--v-theme-primary), 0.35);
    transition: height 300ms ease, background-color 160ms ease;

    &--empty {
      height: 2px;
      border-radius: 0;
      background: rgba(var(--v-theme-on-surface), 0.12);
    }

    &--top {
      background: rgb(var(--v-theme-primary));
    }
  }

  &__months {
    display: flex;
    gap: 6px;
    margin-top: 6px;
    font-size: 10px;
    line-height: 1;
    text-align: center;
    text-transform: uppercase;
    color: rgba(var(--v-theme-on-surface), 0.55);

    > span {
      flex: 1 1 0;
      min-width: 0;
    }
  }

  &__month--top {
    font-weight: 700;
    color: rgb(var(--v-theme-primary));
  }

  &__facts {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 14px 0 0;
    padding: 0;
    list-style: none;
    font-size: 13px;
    line-height: 1.3;

    li {
      display: flex;
      align-items: center;
      gap: 8px;
      min-width: 0;
    }

    .v-icon {
      flex: 0 0 auto;
      color: rgba(var(--v-theme-on-surface), 0.55);
    }
  }

  &__media {
    padding: 16px;
  }

  // Cards are 148px wide (home-media-card). Row 1 holds as many as fit; extra rows collapse to 0 and are clipped.
  &__media-row {
    display: grid;
    grid-template-columns: repeat(auto-fill, 148px);
    grid-template-rows: auto;
    grid-auto-rows: 0;
    gap: 0 12px;
    overflow: hidden;
  }
}
</style>
