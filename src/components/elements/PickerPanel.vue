<template>
  <div
    ref="panelEl"
    class="filters-picker__panel picker-panel"
    @mouseover="kbd.onHover"
  >
    <div
      v-if="showSearch"
      class="picker-panel__search"
    >
      <v-text-field
        v-model="ownQuery"
        density="compact"
        variant="outlined"
        color="primary"
        rounded="lg"
        hide-details
        clearable
        autofocus
        prepend-inner-icon="mdi-magnify"
        :placeholder="t('common.search')"
        :aria-label="t('common.search')"
        @keydown="onSearchKeydown"
      />
      <!-- A compact control next to the search box (e.g. the sort direction). -->
      <slot name="search-append"/>
    </div>

    <section
      v-for="section in sections"
      :key="section.header"
      class="filters-picker__section"
    >
      <div
        v-if="section.header"
        class="filters-picker__title"
      >
        {{ section.header }}
      </div>
      <div class="filters-picker__grid">
        <button
          v-for="option in section.options"
          :key="option.value"
          type="button"
          class="filters-picker__item"
          :class="{'filters-picker__item--active': option.value === modelValue}"
          @mousedown.prevent
          @click="emit('select', option.value)"
        >
          <v-icon
            v-if="option.icon"
            size="16"
          >mdi-{{ option.icon }}</v-icon>
          <span class="filters-picker__label">
            <template
              v-for="(part, index) in highlightPickerMatch(option.title, activeQuery)"
              :key="index"
            >
              <mark
                v-if="part.match"
                class="picker-panel__match"
              >{{ part.text }}</mark>
              <template v-else>{{ part.text }}</template>
            </template>
          </span>
          <v-icon
            v-if="option.value === modelValue && direction"
            size="14"
            class="ms-auto"
          >{{ direction === 'asc' ? 'mdi-sort-ascending' : 'mdi-sort-descending' }}</v-icon>
        </button>
      </div>
    </section>
    <div
      v-if="!sections.length"
      class="filters-picker__empty"
    >
      {{ t('common.no_results') }}
    </div>
  </div>
</template>

<script setup lang="ts">
/** Grouped multi-column option grid shared by the header pickers (sort, group by) and "add filter". */
import '@/assets/styles/picker-panel.scss'
import {computed, nextTick, onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {usePickerKeyboard} from '@/composable/pickerKeyboard'
import {highlightPickerMatch, type PickerEntry, type PickerOption} from '@/utils/pagePickerField'

const props = defineProps<{
  items: PickerEntry[]
  modelValue?: string | null
  /** Marks the active option with the current direction icon. */
  direction?: 'asc' | 'desc'
  /** External filter text (the host field is the search box). */
  query?: string
  /** Render an own search box (when there is no host field). */
  showSearch?: boolean
}>()

const emit = defineEmits<{select: [value: string]}>()

const {t} = useI18n()
const ownQuery = ref<string | null>('')
// `clearable` text fields set the model to null, not ''.
const activeQuery = computed(() => String((props.showSearch ? ownQuery.value : props.query) ?? ''))

const sections = computed(() => {
  const needle = activeQuery.value.trim().toLowerCase()
  const result: Array<{header: string; options: PickerOption[]}> = []
  let current: {header: string; options: PickerOption[]} | null = null
  for (const item of props.items) {
    if (item.kind === 'header') {
      current = {header: item.title, options: []}
      result.push(current)
    } else if (item.kind === 'option') {
      if (!current) {
        current = {header: '', options: []}
        result.push(current)
      }
      if (!needle || item.title.toLowerCase().includes(needle) || item.value.toLowerCase().includes(needle)) {
        current.options.push(item)
      }
    }
  }
  return result.filter((section) => section.options.length)
})

function pickFirst() {
  const first = sections.value[0]?.options[0]
  if (first) emit('select', first.value)
}

const panelEl = ref<HTMLElement | null>(null)
const kbd = usePickerKeyboard(() => panelEl.value)

// Empty query: start on the current value; while searching: on the best (first) match.
const resetKeyboard = () => nextTick(() => kbd.reset(activeQuery.value.trim() ? 'first' : 'selected'))

/** Handles a key from the host search field; true when the key was consumed. */
function handleKeydown(event: KeyboardEvent): boolean {
  const handled = kbd.handle(event, {horizontal: !activeQuery.value})
  if (handled) {
    event.preventDefault()
    event.stopImmediatePropagation()
  }
  return handled
}

function onSearchKeydown(event: KeyboardEvent) {
  if (handleKeydown(event)) return
  // Enter on an empty list must not submit anything around the panel.
  if (event.key === 'Enter') event.preventDefault()
}

onMounted(resetKeyboard)
watch(activeQuery, resetKeyboard)
watch(sections, () => nextTick(kbd.refresh))

defineExpose({pickFirst, handleKeydown, reset: resetKeyboard})
</script>

<style scoped lang="scss">
.picker-panel__search {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 8px;
}

.picker-panel__match {
  padding: 0;
  background: rgba(var(--v-theme-primary), 0.22);
  color: inherit;
  border-radius: 2px;
}
</style>
