<template>
  <v-autocomplete
    ref="field"
    :model-value="modelValue"
    @update:model-value="onSelect"
    v-model:search="search"
    v-model:menu="menuModel"
    @keydown.esc="panelOpen = false"
    @keydown.capture="onFieldKeydown"
        :items="fieldItems"
    item-value="value"
    item-title="title"
    :custom-filter="filterItems"
    rounded="xl"
    variant="outlined"
    density="compact"
    min-width="200"
    :label="deck ? undefined : label"
    :placeholder="deck ? (label || placeholder) : placeholder"
    :aria-label="label || placeholder"
    :class="['page-picker-field', {'page-picker-field--deck': deck}]"
    hide-details
    single-line
    auto-select-first
    :disabled="disabled"
  >
    <!-- Direction lives inside the field: one control for "sort by X ↑/↓". -->
    <template v-if="direction" #prepend-inner>
      <v-btn
        v-tooltip:top="t('filters.change_direction')"
        :aria-label="t('filters.change_direction')"
        class="page-picker-field__dir"
        color="primary"
        variant="text"
        size="x-small"
        icon
        :disabled="disabled || !hasDirection"
        @mousedown.stop.prevent
        @click.stop="emit('toggleDirection')"
      >
        <v-icon size="18">{{ directionIcon }}</v-icon>
      </v-btn>
    </template>

    <template #append-inner>
      <v-menu
        v-if="fieldEl"
        v-model="panelOpen"
        :activator="fieldEl"
        location="bottom start"
        :open-on-click="false"
        :close-on-content-click="false"
        :transition="false"
        content-class="filters-picker-menu"
      >
        <PickerPanel
          ref="panel"
          :items="items"
          :model-value="modelValue"
          :direction="direction && hasDirection ? direction : undefined"
          :query="search"
          @select="pickOption"
        />
      </v-menu>
    </template>

    <template #selection>
      <div class="page-picker-field__selection">
        <v-icon
          v-if="selected?.icon"
          :icon="`mdi-${selected.icon}`"
          size="small"
        />
        <span class="page-picker-field__selection-label">{{ selected?.title || label || placeholder }}</span>
      </div>
    </template>

    <template #item="{ item, props: menuProps }">
      <v-list-subheader v-if="item.raw.kind === 'header'">{{ item.raw.title }}</v-list-subheader>

      <v-divider v-else-if="item.raw.kind === 'divider'"/>

      <v-list-item
        v-else
        v-bind="menuProps"
        :title="undefined"
        :active="item.raw.value === modelValue"
        color="primary"
        density="compact"
      >
        <template #title>
          <div class="text-body-2 py-1">
            <v-icon
              v-if="item.raw.icon"
              :icon="`mdi-${item.raw.icon}`"
              size="small"
            />
            <span class="pl-4">
              <template
                v-for="(part, index) in highlightParts(item.raw.title)"
                :key="index"
              >
                <mark
                  v-if="part.match"
                  class="page-picker-field__match"
                >{{ part.text }}</mark>
                <template v-else>{{ part.text }}</template>
              </template>
            </span>
          </div>
        </template>
        <template v-if="item.raw.value === modelValue && hasDirection" #append>
          <v-icon size="small">{{ directionIcon }}</v-icon>
        </template>
      </v-list-item>
    </template>
  </v-autocomplete>
</template>

<script setup lang="ts">
/**
 * Shared picker for page headers (sort, group by): "[direction] | [icon + selected option]" in one field.
 * Up to 9 options open a dropdown; from 10 a searchable grid panel (same look as "add filter").
 * Purely presentational — the page owns the state and reacts to `update:modelValue` / `toggleDirection`.
 */
import PickerPanel from '@/components/elements/PickerPanel.vue'
import {computed, nextTick, onMounted, ref, shallowRef, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {
  PICKER_PANEL_THRESHOLD,
  highlightPickerMatch,
  type PickerEntry,
  type PickerOption,
} from '@/utils/pagePickerField'

const props = withDefaults(defineProps<{
  modelValue: string | null | undefined
  /** Options already translated; may contain `{kind: 'header'}` / `{kind: 'divider'}` entries. */
  items: PickerEntry[]
  /** Omit for pickers without a direction (e.g. group by). */
  direction?: 'asc' | 'desc'
  placeholder?: string
  label?: string
  /** Compact 40px control for page headers; false renders a regular labelled field. */
  deck?: boolean
  /** False when the current parameter has a fixed order (the direction button is disabled). */
  hasDirection?: boolean
  disabled?: boolean
}>(), {
  direction: undefined,
  placeholder: '',
  label: '',
  deck: true,
  hasDirection: true,
  disabled: false,
})

const emit = defineEmits<{
  'update:modelValue': [value: string]
  toggleDirection: []
}>()

const {t} = useI18n()
const search = ref('')
const field = ref<{$el?: HTMLElement} | null>(null)
// Resolved after mount: an undefined activator would make clicks on the field count as "outside" clicks.
const fieldEl = shallowRef<HTMLElement | undefined>()
onMounted(() => {
  fieldEl.value = field.value?.$el
})
const fieldMenu = ref(false)
const panel = ref<InstanceType<typeof PickerPanel> | null>(null)
const panelOpen = ref(false)

// One source of truth per mode: in panel mode the field's own dropdown never opens
// (its open requests open the panel instead), so the two can't race each other.
const menuModel = computed({
  get: () => (panelMode.value ? false : fieldMenu.value),
  set: (open: boolean) => {
    if (panelMode.value) {
      if (open) panelOpen.value = true
    } else {
      fieldMenu.value = open
    }
  },
})

const options = computed(() => props.items.filter((item): item is PickerOption => item.kind === 'option'))
const panelMode = computed(() => options.value.length >= PICKER_PANEL_THRESHOLD)

function pickOption(value: string) {
  fieldMenu.value = false
  panelOpen.value = false
  search.value = ''
  emit('update:modelValue', value)
}

const fieldItems = computed(() => props.items)

const selected = computed(() => options.value.find((item) => item.value === props.modelValue))

const directionIcon = computed(() =>
  props.direction === 'asc' ? 'mdi-sort-ascending' : 'mdi-sort-descending',
)

function onSelect(value: string | null) {
  if (value == null) return
  const entry = props.items.find((item) => item.kind === 'option' && item.value === value)
  // Headers/dividers are rendered as items but are not selectable.
  if (!entry) return
  fieldMenu.value = false
  panelOpen.value = false
  emit('update:modelValue', value)
}

function filterItems(_title: string, queryText: string, item?: {raw: unknown}): boolean {
  const query = String(queryText || '').trim().toLowerCase()
  if (!query) return true
  const raw = item?.raw as PickerEntry | undefined
  if (!raw || raw.kind !== 'option') return false
  return raw.title.toLowerCase().includes(query) || String(raw.value).toLowerCase().includes(query)
}

const highlightParts = (text: string) => highlightPickerMatch(text, search.value)

// Panel mode: the field keeps focus, so its arrows / Enter drive the option grid.
function onFieldKeydown(event: KeyboardEvent) {
  if (!panelMode.value) return
  if (!panelOpen.value) {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      panelOpen.value = true
      event.preventDefault()
      event.stopImmediatePropagation()
    }
    return
  }
  panel.value?.handleKeydown(event)
}

watch(panelOpen, (open) => {
  if (open) nextTick(() => panel.value?.reset())
})

// Reset the typed query only on a real closed -> open transition (typing re-requests "open" per keystroke).
watch([panelOpen, fieldMenu], ([panel, field], [prevPanel, prevField]) => {
  if ((panel && !prevPanel) || (field && !prevField)) search.value = ''
})
</script>

<style scoped lang="scss">
.page-picker-field--deck {
  flex: 0 0 auto;
  margin-inline: 0 !important;

  :deep(.v-field) {
    --v-input-control-height: 40px;
    font-size: 0.75rem;
  }

  /* Left inset = top/bottom inset around the 28px direction button: (40 - 28) / 2 = 6px. */
  :deep(.v-field--prepended) {
    padding-inline-start: 6px;
  }

  :deep(.v-field__input) {
    min-height: 40px !important;
    max-height: 40px;
    flex-wrap: nowrap !important;
    overflow: hidden;
    padding-top: 0 !important;
    padding-bottom: 0 !important;
    padding-inline: 10px 6px !important;
    align-items: center;
    font-size: 0.75rem !important;
    line-height: 1.2 !important;
  }

  /* Direction button | divider | label: consistent 6/10px paddings. */
  :deep(.v-field__prepend-inner) {
    position: relative;
    align-items: center;
    align-self: center;
    padding-block: 0;
    padding-inline: 0 10px;
    margin-inline-end: 0;

    &::after {
      content: '';
      position: absolute;
      inset-inline-end: 0;
      top: 50%;
      width: 1px;
      height: 20px;
      transform: translateY(-50%);
      background: rgba(var(--v-theme-on-surface), 0.12);
    }
  }

  :deep(.v-field__append-inner) {
    padding-block: 0;
    padding-inline: 0 6px;
    align-self: center;
  }

  :deep(.v-field__append-inner .v-icon) {
    font-size: 16px !important;
  }

  :deep(.v-autocomplete__selection) {
    margin-inline: 0;
    max-width: 100%;
    overflow: hidden;
    font-size: 0.75rem;
    line-height: 1.2;
  }
}

.page-picker-field__dir {
  width: 28px;
  height: 28px;
  margin: 0;
}

.page-picker-field__selection {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  max-width: 100%;
  overflow: hidden;
}

.page-picker-field__selection-label {
  min-width: 0;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

.page-picker-field__match {
  padding: 0;
  background: rgba(var(--v-theme-primary), 0.22);
  color: inherit;
  border-radius: 2px;
}
</style>
