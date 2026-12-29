<template>
  <div class="field bulk-field">
    <div
      class="editing-field-card prop-row"
      :class="[fieldCardClass, {'bulk-row--compact': compact, 'prop-row--empty': editType === 0, 'prop-row--dirty': editType !== 0}]"
    >
      <div class="prop-row__label bulk-row__label" :class="{'bulk-toggle-label': !compact}"
        @click="!compact && $emit('toggle')" :title="field.hint">
        <v-icon
          v-if="showIcons && field.icon"
          :icon="`mdi-${field.icon}`"
          size="18"
          :color="labelIconColor"
          class="prop-row__icon"
        />
        <div class="bulk-row__text">
          <span class="prop-row__name" :title="compact ? field.name : undefined">{{ field.name }}</span>
        </div>
      </div>

      <div class="bulk-row__content" :class="{'bulk-inline': !compact}">
      <div v-if="!compact" class="bulk-actions">
        <button type="button" class="bulk-summary"
          :aria-label="field.name" :aria-expanded="expanded" @click="$emit('toggle')">
          <span v-if="editType && !expanded">{{ modes.find(mode => mode.type === editType)?.label }}</span>
          <BulkEditFieldPreview v-if="previewItems && !expanded" summary :field="field" :items="previewItems"
            :total="selectedTotal" :edit-type="editType" :value="value"/>
          <v-spacer/>
          <v-icon class="bulk-chevron" :icon="expanded ? 'mdi-chevron-up' : 'mdi-chevron-down'" size="18"/>
        </button>
        <v-btn v-if="editType" class="bulk-undo"
          icon="mdi-undo" size="x-small" variant="text"
          :aria-label="t('appbar.undo')" @click="onSetMode(0)"/>
      </div>
      <template v-if="compact || expanded">
      <v-btn-toggle
        v-if="compact"
        :model-value="editType"
        @update:model-value="onSetMode"
        class="bulk-row__modes"
        density="compact"
        variant="outlined"
        rounded="lg"
        divided
        mandatory
      >
        <v-btn
          v-for="mode in modes"
          :key="mode.type"
          :value="mode.type"
          :color="editType === mode.type && mode.type !== 0 ? mode.color : undefined"
          :aria-label="mode.label"
          size="small"
        >
          <v-icon size="16" :icon="mode.icon" :color="mode.type ? mode.color : undefined" />
          <v-tooltip activator="parent" location="top">{{ mode.label }}</v-tooltip>
        </v-btn>
      </v-btn-toggle>
      <v-tabs
        v-else
        class="bulk-row__tabs"
        density="compact"
        :aria-label="field.name"
        :model-value="editType || null"
        mandatory
        @update:model-value="onSetMode"
      >
        <v-tab v-for="mode in modes.slice(1)" :key="mode.type" :value="mode.type" :color="mode.color">
          {{ mode.label }}
        </v-tab>
      </v-tabs>

      <div v-if="editType === BULK_SHIFT || showValueInput" class="bulk-row__body">
        <v-tabs
          v-if="editType === BULK_SHIFT"
          :model-value="value"
          :aria-label="modes.find(mode => mode.type === BULK_SHIFT)?.label"
          class="bulk-row__shifts"
          color="primary"
          density="compact"
          mandatory
          @update:model-value="$emit('update:value', $event)"
        >
          <v-tab v-for="delta in RATING_SHIFTS" :key="delta" :value="delta">
            {{ delta > 0 ? '+' : '−' }}{{ Math.abs(delta) }}
          </v-tab>
        </v-tabs>
        <MetaInputArray
          v-else-if="field.type === 'array'"
          @update:model-value="$emit('update:value', $event)"
          :model-value="Array.isArray(value) ? (value as number[]) : []"
          :meta-id="Number(field.key)"
          :label="compact ? field.name : false"
          :aria-label="field.name"
          :disabled="disabled"
          purpose="bulk"
          variant="outlined"
          hide-details="auto"
          multiple
        />

        <v-number-input
          v-else-if="field.type === 'number'"
          :model-value="numberModel"
          @update:model-value="$emit('update:value', $event)"
          :disabled="disabled"
          :rules="[numberRules]"
          :precision="null"
          control-variant="split"
          hide-details="auto"
          clearable
          variant="outlined"
        />

        <v-textarea
          v-else-if="field.type === 'string'"
          :model-value="typeof value === 'string' ? value : value == null ? '' : String(value)"
          @update:model-value="$emit('update:value', $event)"
          :disabled="disabled"
          hide-details="auto"
          clearable
          auto-grow
          rows="1"
          variant="outlined"
        />

        <v-checkbox
          v-else-if="field.type === 'boolean'"
          :model-value="value"
          @update:model-value="$emit('update:value', $event)"
          :disabled="disabled"
          hide-details
          density="compact"
        />

        <v-text-field
          v-else-if="field.type === 'date'"
          @click="$emit('pick-date')"
          @click:clear="$emit('clear-date')"
          :model-value="value"
          :disabled="disabled"
          hide-details="auto"
          readonly
          clearable
          variant="outlined"
        />

        <div v-else-if="field.type === 'rating'" class="d-flex align-center pt-1">
          <v-rating
            :model-value="typeof value === 'number' ? value : undefined"
            @update:model-value="$emit('update:value', $event)"
            :length="fieldMeta.ratingMax"
            :full-icon="`mdi-${fieldMeta.ratingIcon}`"
            :empty-icon="`mdi-${fieldMeta.ratingIconEmpty || fieldMeta.ratingIcon}`"
            :half-increments="fieldMeta.ratingHalf"
            :half-icon="`mdi-${fieldMeta.ratingIconHalf || fieldMeta.ratingIcon}`"
            :color="fieldMeta.ratingColor"
            :readonly="disabled"
            background-color="grey"
            density="compact"
            clearable
            hover
          />
        </div>

        <div v-else-if="field.type === 'preset-rating'" class="d-flex align-center pt-1">
          <v-rating
            :model-value="typeof value === 'number' ? value : undefined"
            @update:model-value="$emit('update:value', $event)"
            color="yellow-darken-3"
            background-color="grey-darken-1"
            empty-icon="mdi-star-outline"
            half-icon="mdi-star-half-full"
            half-increments
            :readonly="disabled"
            density="compact"
            clearable
            hover
          />
        </div>

        <div v-else-if="field.type === 'preset-favorite'" class="d-flex align-center pt-1">
          <v-checkbox
            :model-value="value"
            @update:model-value="$emit('update:value', $event)"
            :false-value="0"
            :true-value="1"
            false-icon="mdi-heart-outline"
            true-icon="mdi-heart"
            color="pink"
            :disabled="disabled"
            hide-details
            density="compact"
          />
        </div>
      </div>
      <div v-else-if="editType === 1" class="bulk-row__note bulk-row__note--delete">
        {{ t('bulk_editing.hint_delete') }}
      </div>

      <div
        v-if="!previewItems && ratingReplaceInvalid"
        class="bulk-row__note bulk-row__note--warning"
      >
        {{ t('bulk_editing.warn_pick_rating') }}
      </div>

      <BulkEditFieldPreview
        v-if="previewItems"
        :field="field"
        :items="previewItems"
        :total="selectedTotal"
        :edit-type="editType"
        :value="value"
      />
      </template>
    </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import {computed} from 'vue'
import type {PropType} from 'vue'
import {useI18n} from 'vue-i18n'
import MetaInputArray from '@/components/meta/input/MetaInputArray.vue'
import BulkEditFieldPreview from '@/components/dialogs/BulkEditFieldPreview.vue'
import {BULK_SHIFT, RATING_SHIFTS, isInvalidBulkRatingReplace, type BulkPreviewItem} from '@/utils/bulkEditPreview'

interface BulkEditFieldMeta {
  ratingMax?: number
  ratingIcon?: string
  ratingIconEmpty?: string
  ratingIconHalf?: string
  ratingHalf?: boolean
  ratingColor?: string
}

interface BulkEditField {
  key: string | number
  kind?: string
  type: string
  name: string
  icon?: string
  hint?: string
  meta?: BulkEditFieldMeta
}

interface BulkEditMode {
  type: number
  icon: string
  color: string
  label: string
}

const {t} = useI18n()

const props = defineProps({
  field: {
    type: Object as PropType<BulkEditField>,
    required: true,
  },
  editType: {
    type: Number,
    default: 0,
  },
  allModes: {
    type: Array as PropType<BulkEditMode[]>,
    required: true,
  },
  value: {
    type: [String, Number, Boolean, Array] as PropType<string | number | boolean | unknown[] | null>,
    default: null,
  },
  showIcons: Boolean,
  /** Icon-only mode buttons for narrow places such as the inspector. */
  compact: Boolean,
  expanded: Boolean,
  disabled: Boolean,
  /** Loaded selected items; when passed, the row shows current values and the result of the edit. */
  previewItems: {
    type: Array as PropType<BulkPreviewItem[]>,
    default: undefined,
  },
  selectedTotal: {
    type: Number,
    default: 0,
  },
  refreshKey: {
    type: [Number, String],
    default: 0,
  },
})

const numberModel = computed((): number | null => {
  const value = props.value
  if (value == null || value === '') return null
  if (typeof value === 'number') return Number.isFinite(value) ? value : null
  const n = Number(value)
  return Number.isFinite(n) ? n : null
})

const numberRules = (value: unknown) => {
  if (value == null || value === '') return true
  const n = typeof value === 'number' ? value : Number(value)
  return Number.isFinite(n) || t('validation.incorrect_value')
}

const emit = defineEmits(['toggle', 'set-mode', 'update:value', 'pick-date', 'clear-date'])

const onSetMode = (mode: unknown) => {
  if (typeof mode === 'number') emit('set-mode', mode)
}

// Arrays (tags) can also be appended to or have selected tags removed;
// every other field is either replaced or cleared.
const modes = computed(() => {
  const byType = (type: number) => props.allModes.find((mode) => mode.type === type)
  const order = props.field.type === 'array' ? [0, 3, 4, 2, 1]
    : props.field.type === 'preset-rating' ? [0, 2, BULK_SHIFT, 1] : [0, 2, 1]
  return order.map(byType).filter((mode): mode is BulkEditMode => !!mode)
})

const fieldCardClass = computed(() => ({
  'bulk-row--keep': props.editType === 0,
  'bulk-row--delete': props.editType === 1,
  'bulk-row--replace': props.editType === 2,
  'bulk-row--add': props.editType === 3,
  'bulk-row--remove': props.editType === 4,
  'bulk-row--shift': props.editType === BULK_SHIFT,
}))

const showValueInput = computed(() =>
  props.editType === 2 || props.editType === 3 || props.editType === 4
)

/** Changed rows take their mode color; otherwise fields with a well-known color keep it. */
const labelIconColor = computed(() => {
  if (props.editType) return props.allModes.find((mode) => mode.type === props.editType)?.color
  if (props.field.type === 'preset-favorite') return 'pink'
  if (props.field.type === 'preset-rating') return 'yellow-darken-3'
  if (props.field.type === 'rating') return props.field.meta?.ratingColor
  return props.field.key === 'views' ? 'info' : undefined
})

const fieldMeta = computed(() => props.field.meta || {})

const ratingReplaceInvalid = computed(() =>
  isInvalidBulkRatingReplace(props.field, props.editType, props.value)
)
</script>

<style scoped>
/* Row surface, label column, hover/focus and input look come from the shared
   edit-dialog styles (.editing--sections .prop-row). Only bulk-specific bits here. */
.bulk-row--delete {
  box-shadow: inset 3px 0 0 rgb(var(--v-theme-error)) !important;
}

.bulk-row--replace {
  box-shadow: inset 3px 0 0 rgb(var(--v-theme-warning)) !important;
}

.bulk-row--add {
  box-shadow: inset 3px 0 0 rgb(var(--v-theme-success)) !important;
}

.bulk-row--remove {
  box-shadow: inset 3px 0 0 #ff5722 !important;
}

/* Changed rows get a light tint of their mode; the extra classes out-rank the shared transparent surface. */
.editing-field-card.prop-row.prop-row--dirty.prop-row--dirty {
  background: rgba(var(--bulk-accent), 0.07) !important;
}

.bulk-row--shift {
  --bulk-accent: var(--v-theme-primary);
  box-shadow: inset 3px 0 0 rgb(var(--v-theme-primary)) !important;
}

.bulk-row__shifts.v-tabs.v-slide-group {
  margin-block: 0;
}

.bulk-row--compact .bulk-row__shifts :deep(.v-tab.v-btn) {
  padding-inline: 6px;
}

.bulk-field .editing-field-card.prop-row:has(.bulk-row__tabs) {
  padding-block: 16px !important;
}

.bulk-inline:has(> .bulk-row__tabs) {
  row-gap: 12px;
  padding-block: 0;
}

@container (min-width: 421px) {
  .bulk-field .bulk-row__label:has(+ .bulk-inline > .bulk-row__tabs) {
    min-height: max(48px, calc(var(--prop-control-h) + 10px));
  }
}

.bulk-row--delete {
  --bulk-accent: var(--v-theme-error);
}

.bulk-row--replace {
  --bulk-accent: var(--v-theme-warning);
}

.bulk-row--add {
  --bulk-accent: var(--v-theme-success);
}

.bulk-row--remove {
  --bulk-accent: 255, 87, 34;
}

.bulk-row__label {
  align-self: start;
}

.bulk-row__text {
  display: flex;
  flex-direction: column;
  min-width: 0;
  line-height: 1.25;
}

.bulk-row--keep .prop-row__name {
  font-weight: 400;
}

.bulk-row__content {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 6px;
  min-width: 0;
  padding-block: calc((var(--prop-control-h) - 32px) / 2);
}

.bulk-row__modes {
  height: 26px;
  max-width: 100%;
  flex-wrap: nowrap;
}

/* The edit dialog forces `min-height: var(--edit-deck-control-h)` on every
   non-icon button; that inflates these small segmented buttons past the group
   and clips the outline. Keep the original compact sizing. */
.bulk-row__modes :deep(.v-btn) {
  min-height: 0 !important;
  font-size: var(--v-btn-size) !important;
}

.bulk-row--compact .bulk-row__content {
  padding-block: 2px;
}

.bulk-row--compact .bulk-row__modes :deep(.v-btn) {
  width: 30px;
  min-width: 30px;
  height: 100%;
  padding: 0;
}

.bulk-row__body {
  width: 100%;
}

.bulk-row__note {
  padding-inline: 2px;
  font-size: 0.75rem;
}

.bulk-row__note--delete {
  color: rgb(var(--v-theme-error));
}

.bulk-row__note--warning {
  color: rgb(var(--v-theme-warning));
}

@media (max-width: 600px) {
  .bulk-row__modes :deep(.v-btn__prepend) {
    display: none;
  }
}
.bulk-row__content.bulk-inline {
  flex-flow: row wrap;
  align-items: center;
}

.bulk-toggle-label {
  cursor: pointer;
}

.bulk-actions {
  position: relative;
  flex: 1 1 0;
  min-width: 40px;
  padding-inline-end: 12px;
}

.prop-row--dirty .bulk-actions {
  min-width: 76px;
}

.bulk-actions .bulk-undo {
  position: absolute;
  inset-inline-end: 48px;
  top: 50%;
  transform: translateY(-50%);
}

.prop-row--dirty .bulk-chevron {
  margin-inline-start: 36px;
}

.bulk-summary {
  display: flex;
  align-items: center;
  text-align: start;
  overflow-wrap: anywhere;
  gap: 8px;
  width: 100%;
  min-width: 0;
  min-height: 32px;
}

.bulk-summary :deep(.bulk-preview) {
  flex-wrap: nowrap;
  overflow: hidden;
}

.bulk-inline .bulk-row__tabs.v-tabs {
  order: -1;
  margin-block: 0;
  max-width: calc(100% - 82px);
}

.bulk-inline .bulk-row__tabs.v-tabs :deep(.v-slide-group__content) {
  gap: 8px;
}

.bulk-inline .bulk-row__tabs.v-tabs :deep(.v-tab.v-btn) {
  min-width: 124px;
  padding-inline: 36px;
}

.bulk-inline .bulk-row__note,
.bulk-inline > :deep(.bulk-preview) {
  flex-basis: 100%;
}

.bulk-inline .bulk-row__body {
  flex-basis: 100%;
  min-width: 0;
  margin-block: 4px;
}
</style>
