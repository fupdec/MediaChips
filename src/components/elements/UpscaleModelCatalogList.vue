<template>
  <div class="model-catalog" :class="{'model-catalog--compact': compact}">
    <div class="model-catalog__toolbar">
      <div class="model-catalog__summary">
        <slot name="heading" />
        <v-icon v-if="!compact" icon="mdi-harddisk" size="16" />
        <span>{{ t('upscale_models.summary', {installed: installedModels.length, total: models.length, size: formatModelSizeMb(installedBytes)}) }}</span>
      </div>
      <div class="model-catalog__filters" role="radiogroup" :aria-label="t('upscale_models.catalog_title')">
        <button
          v-for="option in filterOptions"
          :key="option.value"
          type="button"
          role="radio"
          class="model-catalog__filter"
          :class="{'is-active': filter === option.value}"
          :aria-checked="filter === option.value"
          @click="filter = option.value"
        >
          {{ option.title }}
          <span class="model-catalog__filter-count">{{ option.count }}</span>
        </button>
      </div>
    </div>

    <div class="model-catalog__list" :role="selectable ? 'radiogroup' : 'list'" :aria-label="t('upscale_models.catalog_title')">
      <div
        v-for="model in visibleModels"
        :key="model.key"
        class="model-catalog__item"
        :class="[`is-${state(model.key)}`, {'is-selectable': selectable, 'is-selected': isSelected(model.key)}]"
        :role="selectable ? 'radio' : 'listitem'"
        :aria-checked="selectable ? isSelected(model.key) : undefined"
        :tabindex="selectable ? 0 : undefined"
        @click="selectable && emit('select', model.key)"
        @keydown.enter.space.prevent="selectable && emit('select', model.key)"
      >
        <div class="model-catalog__tile">
          <v-progress-circular
            v-if="state(model.key) === 'downloading'"
            :model-value="percent(model.key) ?? 0"
            :indeterminate="percent(model.key) == null"
            color="info"
            :size="compact ? 18 : 26"
            width="3"
          />
          <v-icon v-else :icon="state(model.key) === 'installed' ? 'mdi-check-circle' : 'mdi-cloud-download-outline'" :size="compact ? 18 : 22" />
          <span v-if="selectable" class="model-catalog__radio">
            <v-icon :icon="isSelected(model.key) ? 'mdi-radiobox-marked' : 'mdi-radiobox-blank'" size="16" />
          </span>
        </div>

        <div class="model-catalog__body">
          <div class="model-catalog__title">
            <span class="model-catalog__name">{{ model.name }}</span>
            <span v-if="showDefaults && defaultMode(model.key)" class="model-catalog__badge model-catalog__badge--primary">
              {{ t('upscale_models.default_for', {mode: t(`video_upscale.mode_${defaultMode(model.key)}`)}) }}
            </span>
            <template v-if="!compact">
              <span v-for="tag in model.tags" :key="tag" class="model-catalog__badge">{{ t(`upscale_models.tag_${tag}`) }}</span>
            </template>
            <span v-if="model.nonCommercial" class="model-catalog__badge model-catalog__badge--warning">{{ t('upscale_models.non_commercial') }}</span>
            <v-tooltip v-if="compact" location="top" max-width="360" open-on-hover open-on-click open-on-focus>
              <template #activator="{props: tooltipProps}">
                <v-btn
                  v-bind="tooltipProps"
                  icon="mdi-information-outline"
                  variant="text"
                  size="x-small"
                  class="model-catalog__hint"
                  :aria-label="t('common.hint')"
                  @click.stop
                />
              </template>
              <p class="mb-1">{{ t(`upscale_models.catalog.${model.key}`) }}</p>
              <p class="mb-1">{{ model.tags.map(tag => t(`upscale_models.tag_${tag}`)).join(' · ') }}</p>
              <p class="mb-1">{{ stateLabel(model.key) }} · {{ t(state(model.key) === 'installed' ? 'upscale_models.size_on_disk' : 'upscale_models.size_download', {size: formatModelSizeMb(model.binBytes)}) }}</p>
              <p class="mb-0">{{ model.license }} · {{ model.author }}</p>
            </v-tooltip>
          </div>
          <div v-if="!compact" class="model-catalog__description">{{ t(`upscale_models.catalog.${model.key}`) }}</div>
          <div v-if="compact" class="model-catalog__facts">
            <span class="model-catalog__fact">{{ t('upscale_models.model_meta', {scale: model.scale, size: formatModelSizeMb(model.binBytes)}) }}</span>
            <span class="model-catalog__fact">{{ t(`upscale_models.speed_${model.speed}`) }}</span>
          </div>
          <div v-else class="model-catalog__facts">
            <span class="model-catalog__fact" :class="{'is-strong': state(model.key) === 'installed'}">
              <v-icon :icon="state(model.key) === 'installed' ? 'mdi-harddisk' : 'mdi-cloud-outline'" size="14" />
              {{ t(state(model.key) === 'installed' ? 'upscale_models.size_on_disk' : 'upscale_models.size_download', {size: formatModelSizeMb(model.binBytes)}) }}
            </span>
            <span class="model-catalog__fact">
              <v-icon icon="mdi-resize" size="14" />
              {{ model.scale }}×
            </span>
            <span class="model-catalog__fact">
              <v-icon :icon="model.speed === 'fast' ? 'mdi-lightning-bolt-outline' : 'mdi-timer-sand'" size="14" />
              {{ t(`upscale_models.speed_${model.speed}`) }}
            </span>
            <span v-if="!compact" class="model-catalog__fact">
              <v-icon icon="mdi-scale-balance" size="14" />
              {{ model.license }} · {{ model.author }}
            </span>
          </div>
          <v-progress-linear
            v-if="state(model.key) === 'downloading'"
            :model-value="percent(model.key) ?? 0"
            :indeterminate="percent(model.key) == null"
            color="info"
            height="4"
            rounded
            class="model-catalog__progress"
          />
          <div v-if="status(model.key)?.error" class="model-catalog__error">
            <v-icon icon="mdi-alert-circle-outline" size="14" />
            {{ status(model.key)?.error }}
          </div>
        </div>

        <div class="model-catalog__side" @click.stop @keydown.stop>
          <span v-if="!compact || state(model.key) === 'downloading'" class="model-catalog__state">
            {{ stateLabel(model.key) }}
          </span>
          <div class="model-catalog__actions">
            <v-btn
              v-if="compact && state(model.key) === 'downloading'"
              icon="mdi-close"
              variant="text"
              size="small"
              :aria-label="t('upscale_models.cancel_download')"
              :title="t('upscale_models.cancel_download')"
              @click="remove(model.key)"
            />
            <v-btn
              v-else-if="state(model.key) === 'downloading'"
              prepend-icon="mdi-close"
              variant="text"
              size="small"
              rounded="lg"
              @click="remove(model.key)"
            >{{ t('upscale_models.cancel_download') }}</v-btn>
            <v-btn
              v-else-if="state(model.key) === 'available'"
              prepend-icon="mdi-download"
              :variant="compact ? 'text' : 'tonal'"
              color="primary"
              size="small"
              rounded="lg"
              @click="download(model.key)"
            >{{ t(status(model.key)?.error ? 'upscale_models.retry_download' : 'upscale_models.download') }}</v-btn>
            <v-btn
              v-else-if="manage"
              icon="mdi-delete-outline"
              variant="text"
              size="small"
              :aria-label="t('upscale_models.delete')"
              :title="t('upscale_models.delete')"
              @click="remove(model.key)"
            />
          </div>
        </div>
      </div>
      <div v-if="!visibleModels.length" class="model-catalog__empty">{{ t('upscale_models.filter_empty') }}</div>
    </div>
  </div>
</template>

<script setup lang="ts">
import {computed, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import {setNotification} from '@/services/notificationService'
import {
  deleteUpscaleCatalogModel,
  downloadUpscaleCatalogModel,
  formatModelSizeMb,
  upscaleCatalogStatus,
} from '@/services/upscaleCustomModels'
import {UPSCALE_DEFAULT_MODELS, UPSCALE_MODEL_CATALOG} from '@shared/upscaleModelCatalog'

type ModelState = 'installed' | 'downloading' | 'available'
type Filter = 'all' | 'installed' | 'available'

const props = withDefaults(defineProps<{
  /** Rows act as radio buttons (the upscale dialog). */
  selectable?: boolean
  selected?: string | null
  /** Catalog keys left out, e.g. the models already behind the Fast and Quality cards. */
  exclude?: string[]
  /** Installed models can be deleted (settings). */
  manage?: boolean
  showDefaults?: boolean
  /** Denser rows; descriptions and licenses move into a tooltip. */
  compact?: boolean
}>(), {selectable: false, selected: null, exclude: () => [], manage: false, showDefaults: false, compact: false})
const emit = defineEmits<{select: [key: string]}>()
const {t} = useI18n()

const filter = ref<Filter>('all')
const models = computed(() => UPSCALE_MODEL_CATALOG.filter((model) => !props.exclude.includes(model.key)))
const installedModels = computed(() => models.value.filter((model) => state(model.key) === 'installed'))
const installedBytes = computed(() => installedModels.value.reduce((sum, model) => sum + model.binBytes, 0))
const visibleModels = computed(() => {
  if (filter.value === 'all') return models.value
  if (filter.value === 'installed') return installedModels.value
  return models.value.filter((model) => state(model.key) !== 'installed')
})
const filterOptions = computed(() => [
  {value: 'all' as const, title: t('upscale_models.filter_all'), count: models.value.length},
  {value: 'installed' as const, title: t('upscale_models.filter_installed'), count: installedModels.value.length},
  {value: 'available' as const, title: t('upscale_models.filter_available'), count: models.value.length - installedModels.value.length},
])

function status(key: string) {
  return upscaleCatalogStatus.value[key]
}
function state(key: string): ModelState {
  const current = status(key)
  if (current?.downloading) return 'downloading'
  return current?.installed ? 'installed' : 'available'
}
function percent(key: string): number | null {
  return status(key)?.downloadPercent ?? null
}
function stateLabel(key: string): string {
  const current = state(key)
  if (current === 'downloading') {
    const value = percent(key)
    return value == null ? t('upscale_models.state_downloading') : t('upscale_models.state_downloading_percent', {percent: value})
  }
  return t(current === 'installed' ? 'upscale_models.state_installed' : 'upscale_models.state_available')
}
function isSelected(key: string) {
  return props.selectable && props.selected === key
}
function defaultMode(key: string): 'fast' | 'quality' | null {
  if (UPSCALE_DEFAULT_MODELS.fast === key) return 'fast'
  if (UPSCALE_DEFAULT_MODELS.quality === key) return 'quality'
  return null
}
function errorText(error: any): string {
  return error?.response?.data?.message || error?.message || String(error)
}
function download(key: string) {
  void downloadUpscaleCatalogModel(key).catch((error) => {
    setNotification({type: 'error', title: t('upscale_models.catalog_title'), text: errorText(error)})
  })
}
function remove(key: string) {
  void deleteUpscaleCatalogModel(key).catch((error) => {
    setNotification({type: 'error', title: t('upscale_models.catalog_title'), text: errorText(error)})
  })
}
</script>

<style scoped>
.model-catalog {
  display: grid;
  gap: 10px;
}

.model-catalog__toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.model-catalog__summary {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: rgba(var(--v-theme-on-surface), .7);
  font-size: .8125rem;
}

.model-catalog__filters {
  display: inline-flex;
  gap: 2px;
  padding: 3px;
  border: 1px solid rgba(var(--v-theme-on-surface), .07);
  border-radius: 10px;
  background: rgba(var(--v-theme-on-surface), .035);
}

.model-catalog__filter {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 4px 10px;
  border-radius: 7px;
  color: rgba(var(--v-theme-on-surface), .7);
  font-size: .75rem;
  font-weight: 500;
  cursor: pointer;
  transition: background-color .15s, color .15s, box-shadow .15s;
}

.model-catalog__filter.is-active {
  background: rgb(var(--v-theme-surface));
  color: rgb(var(--v-theme-primary));
  box-shadow: 0 1px 3px rgb(0 0 0 / 8%);
}

.model-catalog__filter:focus-visible {
  outline: 2px solid rgb(var(--v-theme-primary));
  outline-offset: 1px;
}

.model-catalog__filter-count {
  min-width: 18px;
  padding: 0 5px;
  border-radius: 9px;
  background: rgba(var(--v-theme-on-surface), .08);
  font-size: .6875rem;
  text-align: center;
}

.model-catalog__list {
  display: grid;
  gap: 8px;
}

.model-catalog__item {
  --model-state: var(--v-theme-on-surface);
  position: relative;
  display: flex;
  align-items: flex-start;
  gap: 12px;
  padding: 12px;
  overflow: hidden;
  border: 1px solid rgba(var(--v-theme-on-surface), .09);
  border-radius: 14px;
  background: rgb(var(--v-theme-surface));
  transition: border-color .15s, background-color .15s, box-shadow .15s;
}

.model-catalog__item::before {
  position: absolute;
  inset: 0 auto 0 0;
  width: 3px;
  background: rgba(var(--model-state), .7);
  content: '';
  opacity: 0;
  transition: opacity .15s;
}

.model-catalog__item.is-installed {
  --model-state: var(--v-theme-success);
}

.model-catalog__item.is-downloading {
  --model-state: var(--v-theme-info);
}

.model-catalog__item.is-installed::before,
.model-catalog__item.is-downloading::before {
  opacity: 1;
}

.model-catalog__item.is-selectable {
  cursor: pointer;
}

.model-catalog__item.is-selectable:hover {
  border-color: rgba(var(--v-theme-primary), .3);
}

.model-catalog__item.is-selected {
  border-color: rgba(var(--v-theme-primary), .6);
  background: rgba(var(--v-theme-primary), .05);
  box-shadow: 0 0 0 1px rgba(var(--v-theme-primary), .25);
}

.model-catalog__item:focus-visible {
  outline: 2px solid rgb(var(--v-theme-primary));
  outline-offset: 2px;
}

.model-catalog__tile {
  position: relative;
  display: grid;
  flex-shrink: 0;
  place-items: center;
  width: 40px;
  height: 40px;
  border-radius: 12px;
  background: rgba(var(--model-state), .1);
  color: rgba(var(--model-state), .55);
}

.model-catalog__item.is-installed .model-catalog__tile,
.model-catalog__item.is-downloading .model-catalog__tile {
  color: rgb(var(--model-state));
}

.model-catalog__radio {
  position: absolute;
  right: -5px;
  bottom: -5px;
  display: grid;
  place-items: center;
  width: 20px;
  height: 20px;
  border-radius: 50%;
  background: rgb(var(--v-theme-surface));
  color: rgba(var(--v-theme-on-surface), .45);
}

.model-catalog__item.is-selected .model-catalog__radio {
  color: rgb(var(--v-theme-primary));
}

.model-catalog__body {
  flex: 1;
  min-width: 0;
}

.model-catalog__title {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px 6px;
}

.model-catalog__name {
  font-size: .9rem;
  font-weight: 600;
}

.model-catalog__badge {
  padding: 1px 7px;
  border-radius: 6px;
  background: rgba(var(--v-theme-on-surface), .06);
  color: rgba(var(--v-theme-on-surface), .7);
  font-size: .6875rem;
  line-height: 1.5;
}

.model-catalog__badge--primary {
  background: rgba(var(--v-theme-primary), .12);
  color: rgb(var(--v-theme-primary));
}

.model-catalog__badge--warning {
  background: rgba(var(--v-theme-warning), .14);
  color: rgb(var(--v-theme-warning));
}

.model-catalog__description {
  margin-top: 4px;
  color: rgba(var(--v-theme-on-surface), .75);
  font-size: .8125rem;
  line-height: 1.45;
}

.model-catalog__facts {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 14px;
  margin-top: 8px;
}

.model-catalog__fact {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  color: rgba(var(--v-theme-on-surface), .55);
  font-size: .75rem;
}

.model-catalog__fact.is-strong {
  color: rgb(var(--v-theme-success));
  font-weight: 500;
}

.model-catalog__progress {
  margin-top: 8px;
}

.model-catalog__error {
  display: flex;
  align-items: flex-start;
  gap: 4px;
  margin-top: 6px;
  color: rgb(var(--v-theme-error));
  font-size: .75rem;
  overflow-wrap: anywhere;
}

.model-catalog__side {
  display: flex;
  flex-shrink: 0;
  flex-direction: column;
  align-items: flex-end;
  gap: 8px;
}

.model-catalog__state {
  padding: 2px 8px;
  border-radius: 999px;
  background: rgba(var(--model-state), .1);
  color: rgba(var(--model-state), .7);
  font-size: .6875rem;
  font-weight: 600;
  white-space: nowrap;
}

.model-catalog__item.is-installed .model-catalog__state,
.model-catalog__item.is-downloading .model-catalog__state {
  color: rgb(var(--model-state));
}

.model-catalog__actions {
  display: flex;
  align-items: center;
  min-height: 28px;
}

.model-catalog--compact {
  gap: 8px;
  container-type: inline-size;
}

.model-catalog--compact .model-catalog__summary {
  flex-wrap: wrap;
  gap: 4px 12px;
}

.model-catalog--compact .model-catalog__list {
  gap: 0;
  border-block: 1px solid rgba(var(--v-theme-on-surface), .08);
}

.model-catalog--compact .model-catalog__item {
  display: grid;
  grid-template-columns: 18px minmax(0, 1fr) auto;
  align-items: center;
  gap: 2px 10px;
  min-height: 42px;
  padding: 5px 0;
  border: 0;
  border-radius: 0;
  background: transparent;
}

.model-catalog--compact .model-catalog__item + .model-catalog__item {
  border-top: 1px solid rgba(var(--v-theme-on-surface), .06);
}

.model-catalog--compact .model-catalog__item::before {
  display: none;
}

.model-catalog--compact .model-catalog__body {
  display: contents;
}

.model-catalog--compact .model-catalog__tile {
  grid-column: 1;
  grid-row: 1;
  width: 18px;
  height: 18px;
  background: transparent;
}

.model-catalog--compact .model-catalog__title {
  grid-column: 2;
  grid-row: 1;
  gap: 2px 6px;
}

.model-catalog--compact .model-catalog__name {
  font-size: .8125rem;
  font-weight: 500;
  overflow-wrap: anywhere;
}

.model-catalog--compact .model-catalog__hint {
  width: 22px;
  height: 22px;
  min-width: 22px;
  padding: 0;
  color: rgba(var(--v-theme-on-surface), .5);
}

.model-catalog--compact .model-catalog__hint :deep(.v-icon) {
  font-size: 16px;
}

.model-catalog--compact .model-catalog__facts {
  grid-column: 2;
  grid-row: 2;
  gap: 2px 10px;
  margin-top: 0;
}

.model-catalog--compact .model-catalog__side {
  grid-column: 3;
  grid-row: 1 / span 2;
  flex-direction: row;
  align-items: center;
  justify-content: flex-end;
  gap: 6px;
}

.model-catalog--compact .model-catalog__progress,
.model-catalog--compact .model-catalog__error {
  grid-column: 2 / -1;
  margin-top: 2px;
}

.model-catalog--compact .model-catalog__empty {
  border: 0;
  border-radius: 0;
}

@container (min-width: 680px) {
  .model-catalog--compact .model-catalog__list {
    grid-template-columns: 18px minmax(0, 1fr) auto auto;
    column-gap: 10px;
  }

  .model-catalog--compact .model-catalog__item {
    grid-column: 1 / -1;
    grid-template-columns: subgrid;
  }

  .model-catalog--compact .model-catalog__empty {
    grid-column: 1 / -1;
  }

  .model-catalog--compact .model-catalog__facts {
    grid-column: 3;
    grid-row: 1;
  }

  .model-catalog--compact .model-catalog__side {
    grid-column: 4;
    grid-row: 1;
  }
}

.model-catalog__empty {
  padding: 16px;
  border: 1px dashed rgba(var(--v-theme-on-surface), .15);
  border-radius: 14px;
  color: rgba(var(--v-theme-on-surface), .6);
  font-size: .8125rem;
  text-align: center;
}

@media (max-width: 600px) {
  .model-catalog__item {
    flex-wrap: wrap;
  }

  .model-catalog__side {
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
    width: 100%;
  }

  .model-catalog--compact .model-catalog__item {
    flex-wrap: nowrap;
  }

  .model-catalog--compact .model-catalog__side {
    width: auto;
  }
}
</style>
