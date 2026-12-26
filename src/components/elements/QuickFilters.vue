<template>
  <section
    v-if="listType"
    class="quick-filters"
    :class="{'quick-filters--blocked': blocked}"
    :title="blocked ? t('filters.quick_or_hint') : undefined"
  >
    <div class="quick-filters__row">
      <v-text-field
        :model-value="text"
        class="quick-filters__text"
        density="compact"
        variant="outlined"
        color="primary"
        bg-color="surface"
        rounded="lg"
        hide-details
        clearable
        single-line
        prepend-inner-icon="mdi-magnify"
        :placeholder="t('filters.quick_search')"
        :disabled="blocked"
        @update:model-value="onText"
      >
        <template
          v-if="listType === 'media'"
          #append-inner
        >
          <v-btn
            icon
            size="x-small"
            variant="text"
            :color="quick.scope === 'name' ? 'primary' : undefined"
            :disabled="blocked"
            :aria-label="scopeLabel"
            v-tooltip:top="scopeLabel"
            @click="update({scope: quick.scope === 'path' ? 'name' : 'path'})"
          >
            <v-icon size="18">{{ quick.scope === 'path' ? 'mdi-folder-search-outline' : 'mdi-format-title' }}</v-icon>
          </v-btn>
        </template>
      </v-text-field>
      <v-chip
        v-if="listType === 'media'"
        size="small"
        :variant="quick.unwatched ? 'flat' : 'tonal'"
        :color="quick.unwatched ? 'primary' : undefined"
        prepend-icon="mdi-eye-off-outline"
        :disabled="blocked"
        @click="update({unwatched: !quick.unwatched})"
      >
        {{ t('filters.quick_unwatched') }}
      </v-chip>
      <v-chip
        size="small"
        :variant="quick.addedDays != null ? 'flat' : 'tonal'"
        :color="quick.addedDays != null ? 'primary' : undefined"
        prepend-icon="mdi-calendar-plus"
        append-icon="mdi-menu-down"
        :disabled="blocked"
      >
        {{ addedLabel }}
        <v-menu activator="parent">
          <v-list
            density="compact"
            nav
            rounded="lg"
            class="pa-1"
            min-width="0"
          >
            <v-list-item
              v-for="option in addedOptions"
              :key="String(option.days)"
              :active="quick.addedDays === option.days"
              min-height="28"
              class="px-3"
              @click="update({addedDays: option.days})"
            >
              <v-list-item-title style="font-size: 0.8125rem">
                {{ option.label }}
              </v-list-item-title>
            </v-list-item>
          </v-list>
        </v-menu>
      </v-chip>
      <v-chip
        size="small"
        :variant="quick.favorite ? 'flat' : 'tonal'"
        :color="quick.favorite ? 'primary' : undefined"
        prepend-icon="mdi-heart"
        :disabled="blocked"
        @click="update({favorite: !quick.favorite})"
      >
        {{ t('filters.quick_favorite') }}
      </v-chip>
      <v-rating
        :model-value="quick.ratingMin ?? 0"
        class="quick-filters__rating"
        density="compact"
        :size="22"
        color="grey-darken-1"
        active-color="#fbc02d"
        hover
        half-increments
        clearable
        :disabled="blocked"
        :aria-label="t('filters.quick_rating')"
        v-tooltip:top="t('filters.quick_rating')"
        @update:model-value="(value: string | number) => update({ratingMin: Number(value) > 0 ? Number(value) : null})"
      />
      <div
        v-if="showDuration"
        class="quick-filters__duration"
      >
      <v-icon
        size="16"
        class="quick-filters__icon"
        v-tooltip:top="t('filters.quick_duration')"
      >
        mdi-timer-outline
      </v-icon>
      <v-range-slider
        v-model="range"
        class="quick-filters__slider"
        :color="durationActive ? 'primary' : 'grey'"
        track-color="grey-lighten-1"
        density="compact"
        hide-details
        :min="0"
        :max="MAX_MINUTES"
        :thumb-size="14"
        :track-size="3"
        thumb-label
        :aria-label="t('filters.quick_duration')"
        :step="1"
        :disabled="blocked"
        @end="commitRange"
      >
        <template #thumb-label="{modelValue}">
          {{ formatMinutes(Number(modelValue)) }}
        </template>
      </v-range-slider>
      </div>
      <v-btn
        v-if="active"
        variant="tonal"
        size="small"
        rounded="lg"
        prepend-icon="mdi-filter-off-outline"
        @click="reset"
      >
        {{ t('common.reset') }}
      </v-btn>
    </div>
  </section>
</template>

<script setup lang="ts">
import {computed, onBeforeUnmount, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {getReadableDuration} from '@/services/formatUtils'
import {isVideoMediaType} from '@/utils/mediaType'
import {
  buildQuickFilterRows,
  emptyQuickFilter,
  isQuickFilterActive,
  QUICK_ADDED_DAYS,
  quickFiltersBlockedByOr,
  type QuickFilterState,
  type QuickListType,
} from '@/utils/quickFilters'

const emit = defineEmits<{change: []}>()

const {t} = useI18n()
const appStore = useAppStore()
const itemsStore = useItemsStore()

/** Slider works in minutes; the top end means "no upper limit". */
const MAX_MINUTES = 180
const TEXT_DEBOUNCE_MS = 350

const quick = computed(() => itemsStore.quick)
const listType = computed<QuickListType | null>(() => {
  const type = itemsStore.type
  return type === 'media' || type === 'tag' ? type : null
})
const mediaType = computed(() => {
  const id = Number(itemsStore.environment?.media_type_id)
  return appStore.mediaTypes?.find((item) => item.id === id) ?? null
})
const showDuration = computed(() => listType.value === 'media' && isVideoMediaType(mediaType.value))

const text = ref(itemsStore.quick.text)
const range = ref<[number, number]>(toRange(itemsStore.quick))
let textTimer: ReturnType<typeof setTimeout> | null = null

const active = computed(() => listType.value != null && isQuickFilterActive(quick.value, listType.value))
const blocked = computed(() => quickFiltersBlockedByOr(itemsStore.filters, itemsStore.filtersJoin))

const scopeLabel = computed(() => t(quick.value.scope === 'path' ? 'filters.quick_scope_all' : 'filters.quick_scope_name'))

const addedLabel = computed(() => (
  addedOptions.value.find((option) => option.days === quick.value.addedDays)?.label ?? t('filters.quick_added')
))

const addedOptions = computed(() => [
  {days: null as number | null, label: t('filters.quick_added_any')},
  ...QUICK_ADDED_DAYS.map((days) => ({
    days: days as number | null,
    label: t(days === 7 ? 'filters.quick_added_week' : days === 30 ? 'filters.quick_added_month' : 'filters.quick_added_year'),
  })),
])

function toRange(state: QuickFilterState): [number, number] {
  return [
    state.durationMin != null ? Math.round(state.durationMin / 60) : 0,
    state.durationMax != null ? Math.round(state.durationMax / 60) : MAX_MINUTES,
  ]
}

/** Full range means no duration filter: the slider then looks neutral, not active. */
const durationActive = computed(() => range.value[0] > 0 || range.value[1] < MAX_MINUTES)

function formatMinutes(minutes: number): string {
  if (minutes <= 0) return '0'
  return minutes >= MAX_MINUTES ? '∞' : getReadableDuration(minutes * 60)
}

/** What the list actually receives: a change that leaves this the same must not reload the list. */
function conditionsKey(state: QuickFilterState): string {
  return JSON.stringify(buildQuickFilterRows(state, listType.value ?? 'media').map((row) => [row.param, row.cond, row.val]))
}

function update(patch: Partial<QuickFilterState>) {
  const before = conditionsKey(itemsStore.quick)
  itemsStore.quick = {...itemsStore.quick, ...patch}
  if (conditionsKey(itemsStore.quick) === before) return
  itemsStore.updateState({key: 'page', value: 1})
  emit('change')
}

function onText(value: string | null) {
  text.value = value ?? ''
  if (textTimer) clearTimeout(textTimer)
  textTimer = setTimeout(() => {
    textTimer = null
    if (text.value.trim() !== itemsStore.quick.text.trim()) update({text: text.value})
  }, TEXT_DEBOUNCE_MS)
}

function commitRange() {
  const [min, max] = range.value
  update({
    durationMin: min > 0 ? min * 60 : null,
    durationMax: max < MAX_MINUTES ? max * 60 : null,
  })
}

function reset() {
  if (textTimer) clearTimeout(textTimer)
  textTimer = null
  itemsStore.quick = emptyQuickFilter()
  itemsStore.updateState({key: 'page', value: 1})
  emit('change')
}

// The store can be reset elsewhere (reset chip, leaving the page): follow it.
watch(() => itemsStore.quick, (state) => {
  // Applying a saved view replaces the store; drop a pending search so it cannot overwrite the restored text.
  if (textTimer) {
    clearTimeout(textTimer)
    textTimer = null
  }
  text.value = state.text
  range.value = toRange(state)
})

onBeforeUnmount(() => {
  if (textTimer) clearTimeout(textTimer)
})
</script>

<style scoped lang="scss">
// One control height and one font size for every control in the block.
.quick-filters {
  --qf-h: 30px;
  min-width: 0;
  margin-bottom: 8px;
  padding: 8px;
  border-radius: 12px;
  background: rgba(var(--v-theme-on-surface), 0.04);
  font-size: 0.8125rem;

  &--blocked {
    opacity: 0.55;
  }
}

.quick-filters__row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px 8px;
  min-width: 0;
}

.quick-filters__text {
  flex: 0 1 200px;
  min-width: 140px;
  max-width: 200px;
  font-size: inherit;

  :deep(.v-field) {
    --v-input-control-height: var(--qf-h);
    --v-field-padding-top: 0px;
    --v-field-padding-bottom: 0px;
    --v-field-input-padding-top: 0px;
    --v-field-input-padding-bottom: 0px;
    min-height: var(--qf-h);
    font-size: inherit;
  }

  :deep(.v-field__input) {
    min-height: var(--qf-h);
    padding-top: 0;
    padding-bottom: 0;
    align-items: center;
  }

  :deep(.v-field__prepend-inner),
  :deep(.v-field__append-inner),
  :deep(.v-field__clearable) {
    align-items: center;
    padding-top: 0;
  }

  :deep(.v-field__prepend-inner .v-icon) {
    color: rgb(var(--v-theme-primary));
    opacity: 0.9;
  }

  :deep(.v-icon) {
    font-size: 16px;
  }

  :deep(.v-btn--icon.v-btn--size-x-small) {
    width: 22px;
    height: 22px;
  }
}

.quick-filters :deep(.v-chip),
.quick-filters > .quick-filters__row > .v-btn {
  height: var(--qf-h);
  font-size: inherit;
}

.quick-filters__rating {
  display: inline-flex;
  flex: 0 0 auto;
  align-items: center;
  height: var(--qf-h);

  :deep(.v-rating__wrapper),
  :deep(.v-rating__item) {
    align-items: center;
  }

  :deep(.v-btn) {
    height: auto;
    line-height: 1;
  }
}

.quick-filters__duration {
  display: flex;
  flex: 0 1 240px;
  align-items: center;
  gap: 8px;
  min-width: 170px;
  height: var(--qf-h);
}

.quick-filters__icon {
  flex: 0 0 auto;
  opacity: 0.7;
}

.quick-filters__slider {
  flex: 1 1 auto;
  min-width: 70px;
  --v-input-control-height: var(--qf-h);
}
</style>
