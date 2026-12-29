<template>
  <div class="option-cards">
    <div :id="labelId" class="option-cards__label">{{ label }}</div>
    <div class="option-cards__grid" role="radiogroup" :aria-labelledby="labelId">
      <button
        v-for="(option, index) in options"
        :key="option.value"
        type="button"
        role="radio"
        class="option-cards__card"
        :class="{'is-selected': selected === option.value}"
        :aria-checked="selected === option.value"
        :disabled="disabled"
        :tabindex="selected === option.value || (!selected && index === 0) ? 0 : -1"
        @click="selected = option.value"
        @keydown="move($event, index)"
      >
        <span class="option-cards__icon"><v-icon :icon="option.icon" size="20"/></span>
        <span class="option-cards__title">{{ option.title }}</span>
        <span class="option-cards__hint">{{ option.hint }}</span>
      </button>
    </div>
  </div>
</template>

<script setup lang="ts" generic="T extends string">
import {useId} from 'vue'

/** One choice out of a few, each with an icon and a short description. */
const props = defineProps<{
  label: string
  options: {value: T; title: string; hint: string; icon: string}[]
  disabled?: boolean
}>()
const selected = defineModel<T>()
const labelId = useId()

/** Arrow keys move the choice, as in a native radio group. */
function move(event: KeyboardEvent, index: number) {
  const step = ['ArrowRight', 'ArrowDown'].includes(event.key) ? 1 : ['ArrowLeft', 'ArrowUp'].includes(event.key) ? -1 : 0
  if (!step) return
  event.preventDefault()
  const next = (index + step + props.options.length) % props.options.length
  selected.value = props.options[next].value
  const cards = (event.currentTarget as HTMLElement).parentElement?.querySelectorAll<HTMLButtonElement>('button')
  cards?.[next]?.focus()
}
</script>

<style scoped>
.option-cards {
  width: 100%;
  min-width: 0;
}

.option-cards__label {
  margin-bottom: 8px;
  font-size: .875rem;
  font-weight: 600;
}

.option-cards__grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
  gap: 8px;
}

.option-cards__card {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  align-content: start;
  align-items: center;
  gap: 8px 10px;
  min-width: 0;
  padding: 12px;
  border: 1px solid rgba(var(--v-theme-on-surface), .1);
  border-radius: 14px;
  background: rgba(var(--v-theme-on-surface), .025);
  color: inherit;
  text-align: start;
  overflow-wrap: anywhere;
  cursor: pointer;
  transition: background-color .15s, border-color .15s;
}

.option-cards__card:not(:disabled, .is-selected):hover {
  border-color: rgba(var(--v-theme-primary), .35);
  background: rgba(var(--v-theme-primary), .05);
}

.option-cards__card:focus-visible {
  outline: 2px solid rgb(var(--v-theme-primary));
  outline-offset: 2px;
}

.option-cards__card.is-selected {
  border-color: rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), .1);
}

.option-cards__card:disabled {
  cursor: default;
}

.option-cards__card:disabled:not(.is-selected) {
  opacity: .45;
}

.option-cards__icon {
  display: grid;
  place-items: center;
  width: 32px;
  height: 32px;
  border-radius: 10px;
  background: rgba(var(--v-theme-on-surface), .06);
  transition: background-color .15s, color .15s;
}

.is-selected .option-cards__icon {
  background: rgb(var(--v-theme-primary));
  color: rgb(var(--v-theme-on-primary));
}

.option-cards__title {
  font-size: .875rem;
  font-weight: 600;
  line-height: 1.3;
}

.option-cards__hint {
  grid-column: 1 / -1;
  color: rgba(var(--v-theme-on-surface), .65);
  font-size: .75rem;
  line-height: 1.4;
}

.option-cards__hint::first-letter {
  text-transform: uppercase;
}

@media (prefers-reduced-motion: reduce) {
  .option-cards__card,
  .option-cards__icon {
    transition: none;
  }
}
</style>
