<template>
  <span v-if="summary && !editType && preview.entries.length > 1" class="text-body-2 text-medium-emphasis">
    {{ summaryText }}
  </span>
  <div v-else-if="items.length" class="bulk-preview">
    <span v-if="!summary" class="bulk-preview__label">
      {{ editType && warning !== 'pick_rating' ? t('bulk_editing.preview_result') : t('bulk_editing.preview_now') }}
    </span>
    <span
      v-for="entry in visibleEntries"
      :key="entry.value"
      class="bulk-preview__value"
      :class="[`bulk-preview__value--${entryState(entry)}`, {'bulk-preview__value--tinted': tagColor(entry)}]"
      :style="tagColor(entry) ? {'--tag-color': tagColor(entry)} : undefined"
      :title="entryTitle(entry)"
    >
      <v-icon v-if="entryState(entry) === 'added'" size="12" icon="mdi-plus" />
      <v-icon v-else-if="entryState(entry) === 'removed'" size="12" icon="mdi-minus" />
      <span v-if="tagColor(entry)" class="bulk-preview__dot" aria-hidden="true" />
      <v-icon
        v-if="entryIcon(entry)"
        size="13"
        :icon="entryIcon(entry)?.icon"
        :color="entryIcon(entry)?.color"
      />
      <span
        v-if="entryLabel(entry)"
        class="bulk-preview__text"
        :class="{'bulk-preview__text--empty': !entry.value}"
      >{{ entryLabel(entry) }}</span>
      <span class="bulk-preview__count">
        {{ entry.before === entry.after ? entry.before : `${entry.before} → ${entry.after}` }}
      </span>
    </span>
    <span v-if="hiddenCount" class="bulk-preview__more">+{{ hiddenCount }}</span>
  </div>

  <div v-if="warning" class="bulk-preview-note bulk-preview-note--warning">
    <v-icon size="14" icon="mdi-alert-outline" />
    {{ warningText }}
  </div>
  <div v-if="!summary && editType && !partial && warning !== 'pick_tags' && warning !== 'pick_rating'" class="bulk-preview-note">
    {{ t('bulk_editing.affected_count', {count: preview.affected, total}) }}
  </div>
</template>

<script setup lang="ts">
import {computed} from 'vue'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {
  buildBulkFieldPreview,
  getBulkEditWarning,
  pickVisibleEntries,
  type BulkPreviewEntry,
  type BulkPreviewField,
  type BulkPreviewItem,
} from '@/utils/bulkEditPreview'
import {resolveTagChipColor} from '@shared/tagChipColor'

const VISIBLE_LIMIT = 8

const props = defineProps<{
  field: BulkPreviewField & {meta?: {color?: unknown; ratingIcon?: string; ratingColor?: string}}
  /** Selected items that are loaded in the list. */
  items: BulkPreviewItem[]
  /** Size of the whole selection. */
  summary?: boolean
  total: number
  editType: number
  value: unknown
}>()

const {t} = useI18n()
const appStore = useAppStore()

const preview = computed(() =>
  buildBulkFieldPreview(props.field, props.items, props.editType, props.value))
const summaryText = computed(() => {
  const entries = preview.value.entries
  const filled = entries.filter(entry => entry.value)
  if (props.field.type === 'preset-favorite') return `${filled[0]?.before ?? 0} / ${props.items.length}`
  const empty = entries.find(entry => !entry.value)?.before
  const numbers = filled.map(entry => Number(entry.value)).sort((a, b) => a - b)
  const range = ['number', 'rating', 'preset-rating'].includes(props.field.type) && numbers.every(Number.isFinite)
  const label = filled.length === 1 ? entryLabel(filled[0])
    : range ? `${numbers[0]}–${numbers.at(-1)}` : t('bulk_editing.distinct', {count: filled.length})
  return empty ? `${label} · ${t('bulk_editing.value_empty')} × ${empty}` : label
})
const visibleEntries = computed(() => pickVisibleEntries(preview.value.entries, props.summary ? 3 : VISIBLE_LIMIT))
const hiddenCount = computed(() => preview.value.entries.length - visibleEntries.value.length)
const warning = computed(() => getBulkEditWarning(props.field, props.editType, props.value))
const warningText = computed(() => {
  if (warning.value === 'pick_tags') return t('bulk_editing.warn_pick_tags')
  if (warning.value === 'pick_rating') return t('bulk_editing.warn_pick_rating')
  return t('bulk_editing.warn_will_clear')
})
const partial = computed(() => props.items.length < props.total)

function entryState(entry: BulkPreviewEntry) {
  if (entry.before === entry.after) return 'same'
  // "Not set" growing or shrinking is a side effect, not a value being added or removed.
  if (!entry.value) return entry.after ? 'same' : 'gone'
  return entry.after > entry.before ? 'added' : 'removed'
}

function entryLabel({value}: BulkPreviewEntry) {
  if (!value) return t('bulk_editing.value_empty')
  switch (props.field.type) {
    case 'array':
      return appStore.tagsById.get(Number(value))?.name || `#${value}`
    case 'boolean':
      return value === '1' ? t('common.yes') : t('common.no')
    case 'preset-favorite':
      return ''
    default:
      return value
  }
}

/** Only colors the user gave to tags, and only when the category has colors enabled. */
function tagColor({value}: BulkPreviewEntry) {
  if (props.field.type !== 'array' || !value) return undefined
  return resolveTagChipColor(!!props.field.meta?.color, appStore.tagsById.get(Number(value))?.color)
}

function entryIcon({value}: BulkPreviewEntry): {icon: string; color?: string} | undefined {
  if (!value) return undefined
  switch (props.field.type) {
    case 'preset-favorite':
      return {icon: 'mdi-heart', color: 'pink'}
    case 'preset-rating':
      return {icon: 'mdi-star', color: 'yellow-darken-3'}
    case 'rating':
      return {
        icon: `mdi-${props.field.meta?.ratingIcon || 'star'}`,
        color: props.field.meta?.ratingColor || 'yellow-darken-3',
      }
    default:
      return undefined
  }
}

function entryTitle(entry: BulkPreviewEntry) {
  const label = entryLabel(entry) || t('meta.default_names.favorite')
  return `${label}: ${t('bulk_editing.value_counts', {before: entry.before, after: entry.after})}`
}
</script>

<style scoped>
.bulk-preview {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px 6px;
  max-width: 100%;
  font-size: 0.75rem;
  line-height: 1.35;
}

.bulk-preview__label,
.bulk-preview__more,
.bulk-preview-note {
  color: rgba(var(--v-theme-on-surface), 0.65);
}

.bulk-preview__value {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  max-width: 260px;
  padding: 2px 8px;
  border-radius: 6px;
  background: rgba(var(--v-theme-on-surface), 0.07);
}

.bulk-preview__value--tinted.bulk-preview__value--same {
  background: color-mix(in srgb, var(--tag-color) 16%, transparent);
}

.bulk-preview__dot {
  flex-shrink: 0;
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--tag-color);
  /* Keeps white and black tag colors visible on both themes. */
  box-shadow: 0 0 0 1px rgba(var(--v-theme-on-surface), 0.2);
}

.bulk-preview__text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.bulk-preview__text--empty {
  font-style: italic;
}

.bulk-preview__count {
  flex-shrink: 0;
  font-variant-numeric: tabular-nums;
  opacity: 0.7;
}

.bulk-preview__value--added {
  background: rgba(var(--v-theme-success), 0.18);
}

.bulk-preview__value--removed {
  background: rgba(var(--v-theme-error), 0.16);
}

.bulk-preview__value--removed .bulk-preview__text,
.bulk-preview__value--gone .bulk-preview__text {
  text-decoration: line-through;
}

.bulk-preview-note {
  display: flex;
  align-items: center;
  gap: 4px;
  font-size: 0.75rem;
}

.bulk-preview-note--warning {
  color: rgb(var(--v-theme-on-surface));
}

.bulk-preview-note--warning .v-icon {
  color: rgb(var(--v-theme-warning));
}
</style>
