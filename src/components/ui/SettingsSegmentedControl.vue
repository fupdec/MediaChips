<script setup lang="ts" generic="T extends string | number">
import {nextTick, onBeforeUnmount, onMounted, ref, watch} from 'vue'

const props = defineProps<{
  modelValue: T
  label: string
  items: Array<{value: T; title: string; icon?: string; badge?: string; disabled?: boolean; tooltip?: string}>
  disabled?: boolean
  compact?: boolean
}>()

const emit = defineEmits<{'update:modelValue': [value: T]}>()
const root = ref<HTMLElement>()
const stacked = ref(false)
let observer: ResizeObserver | undefined
let frame: number | undefined

const pixels = (value: string) => parseFloat(value) || 0

// Shrink-wrapped parents change width when the control stacks, so measure the
// nearest ancestor whose width is independent of the control.
function layoutAncestors(element: HTMLElement): HTMLElement[] {
  const ancestors: HTMLElement[] = []
  let parent = element.parentElement
  while (parent) {
    ancestors.push(parent)
    const grand = parent.parentElement
    if (!grand) break
    const style = getComputedStyle(parent)
    const outer = getComputedStyle(grand)
    const inline = style.display.startsWith('inline')
    const flexParent = outer.display === 'flex' || outer.display === 'inline-flex'
    const rowFlex = flexParent && !outer.flexDirection.startsWith('column')
    const gridParent = outer.display === 'grid' || outer.display === 'inline-grid'
    const shrinkFlex = rowFlex && (style.flexBasis === 'auto' || style.flexBasis === 'content') && pixels(style.flexGrow) === 0
    const shrinkGrid = gridParent && ['start', 'flex-start', 'end', 'flex-end', 'center'].includes(style.justifySelf === 'auto' ? outer.justifyItems : style.justifySelf)
    if (!inline && !shrinkFlex && !shrinkGrid) break
    parent = grand
  }
  return ancestors
}

function measure() {
  const element = root.value
  if (!element || !element.getClientRects().length) return
  const buttons = Array.from(element.querySelectorAll<HTMLButtonElement>(':scope > .settings-segmented__option'))
  if (buttons.length < 2) {
    stacked.value = false
    return
  }
  const ancestors = layoutAncestors(element)
  const container = ancestors[ancestors.length - 1]
  if (!container) return

  // Measure a detached-from-flow copy to retain the natural horizontal widths.
  const clone = element.cloneNode(true) as HTMLElement
  clone.classList.remove('settings-segmented--stacked')
  clone.setAttribute('aria-hidden', 'true')
  clone.inert = true
  clone.removeAttribute('id')
  clone.querySelectorAll('[id]').forEach(node => node.removeAttribute('id'))
  Object.assign(clone.style, {
    position: 'absolute',
    visibility: 'hidden',
    pointerEvents: 'none',
    display: 'inline-flex',
    flexDirection: 'row',
    flexWrap: 'nowrap',
    width: 'max-content',
    minWidth: '0',
    maxWidth: 'none',
    margin: '0',
    inset: '0 auto auto 0',
  })
  clone.querySelectorAll<HTMLElement>(':scope > .settings-segmented__option').forEach(button => {
    button.style.flex = '0 0 auto'
    button.style.width = 'auto'
    button.style.maxWidth = 'none'
    button.style.whiteSpace = 'nowrap'
  })
  element.parentElement!.appendChild(clone)
  const required = clone.getBoundingClientRect().width
  clone.remove()

  const outer = getComputedStyle(container)
  let available = container.getBoundingClientRect().width
    - pixels(outer.paddingLeft) - pixels(outer.paddingRight)
    - pixels(outer.borderLeftWidth) - pixels(outer.borderRightWidth)

  // Account for padding and borders of intermediate shrink-wrapped parents.
  for (const ancestor of ancestors.slice(0, -1)) {
    const style = getComputedStyle(ancestor)
    available -= pixels(style.paddingLeft) + pixels(style.paddingRight)
      + pixels(style.borderLeftWidth) + pixels(style.borderRightWidth)
      + pixels(style.marginLeft) + pixels(style.marginRight)
  }
  const style = getComputedStyle(element)
  available -= pixels(style.marginLeft) + pixels(style.marginRight)

  stacked.value = required > available + 1
}

function scheduleMeasure() {
  if (frame !== undefined) return
  frame = requestAnimationFrame(() => {
    frame = undefined
    measure()
  })
}

onMounted(() => {
  measure()
  if (typeof ResizeObserver !== 'undefined' && root.value) {
    observer = new ResizeObserver(scheduleMeasure)
    observer.observe(root.value)
    for (const ancestor of layoutAncestors(root.value)) observer.observe(ancestor)
  }
  document.fonts?.ready.then(() => {
    if (root.value) scheduleMeasure()
  })
})

watch(() => [props.items, props.compact], async () => {
  await nextTick()
  measure()
}, {deep: true})

onBeforeUnmount(() => {
  observer?.disconnect()
  if (frame !== undefined) cancelAnimationFrame(frame)
})


function moveSelection(event: KeyboardEvent, value: T) {
  const step = event.key === 'ArrowRight' || event.key === 'ArrowDown' ? 1
    : event.key === 'ArrowLeft' || event.key === 'ArrowUp' ? -1 : 0
  if (!step || props.disabled) return
  const items = props.items.filter(item => !item.disabled)
  if (!items.length) return
  event.preventDefault()
  const index = items.findIndex(item => item.value === value)
  const next = items[(index + step + items.length) % items.length]
  emit('update:modelValue', next.value)
  const group = (event.currentTarget as HTMLElement).parentElement
  const buttons = group?.querySelectorAll<HTMLButtonElement>('button:not(:disabled)')
  buttons?.[(index + step + items.length) % items.length]?.focus()
}
</script>

<template>
  <div ref="root" class="settings-segmented" :class="{'settings-segmented--compact': compact, 'settings-segmented--stacked': stacked}" role="radiogroup" :aria-label="label">
    <button
      v-for="item in items"
      :key="item.value"
      type="button"
      role="radio"
      :aria-checked="modelValue === item.value"
      :tabindex="modelValue === item.value ? 0 : -1"
      :disabled="disabled || item.disabled"
      @click="emit('update:modelValue', item.value)"
      @keydown="moveSelection($event, item.value)"
      class="settings-segmented__option"
      :title="item.tooltip"
      :class="{'is-selected': modelValue === item.value, 'is-disabled': disabled || item.disabled}"
    >
      <v-icon v-if="item.icon" :icon="item.icon" size="18"/>
      <span>{{ item.title }}</span>
      <span v-if="item.badge" class="settings-segmented__badge">{{ item.badge }}</span>
    </button>
  </div>
</template>

<style scoped>
.settings-segmented {
  display: inline-flex;
  flex-wrap: wrap;
  gap: 4px;
  box-sizing: border-box;
  min-width: 0;
  max-width: 100%;
  padding: 4px;
  border: 1px solid rgba(var(--v-theme-on-surface), .07);
  border-radius: 14px;
  background: rgba(var(--v-theme-on-surface), .035);
}

.settings-segmented__option {
  position: relative;
  display: flex;
  flex: 1 0 auto;
  box-sizing: border-box;
  max-width: 100%;
  align-items: center;
  justify-content: center;
  gap: 8px;
  min-height: 38px;
  padding: 8px 14px;
  border: 1px solid transparent;
  border-radius: 10px;
  color: rgba(var(--v-theme-on-surface), .7);
  font-size: .875rem;
  line-height: 1.4;
  cursor: pointer;
  transition: background-color .15s, color .15s, box-shadow .15s;
}

.settings-segmented--stacked {
  flex-direction: column;
  flex-wrap: nowrap;
  align-items: stretch;
  width: 100%;
}

.settings-segmented--stacked .settings-segmented__option {
  flex: 0 0 auto;
  width: 100%;
}

.settings-segmented__option > span {
  min-width: 0;
  overflow-wrap: anywhere;
}

.settings-segmented__option > .v-icon {
  flex-shrink: 0;
}

.settings-segmented__option:hover {
  background: rgba(var(--v-theme-primary), .05);
}

.settings-segmented__option.is-selected {
  background: rgb(var(--v-theme-surface));
  border-color: rgba(var(--v-theme-primary), .18);
  color: rgb(var(--v-theme-primary));
  box-shadow: 0 1px 4px rgb(0 0 0 / 7%);
}

.settings-segmented__option:focus-visible {
  outline: 2px solid rgb(var(--v-theme-primary));
  outline-offset: 2px;
}

.settings-segmented__badge {
  padding: 2px 6px;
  border-radius: 5px;
  background: rgba(var(--v-theme-warning), .1);
  color: rgb(var(--v-theme-warning));
  font-size: .625rem;
  font-weight: 600;
  line-height: 1.4;
}

.settings-segmented__option.is-disabled {
  opacity: .45;
  cursor: default;
}

.settings-segmented--compact {
  padding: 3px;
  gap: 3px;
  border-radius: 11px;
}

.settings-segmented--compact .settings-segmented__option {
  min-height: 28px;
  padding: 4px 9px;
  border-radius: 8px;
  font-size: .75rem;
}

@media (prefers-reduced-motion: reduce) {
  .settings-segmented__option {
    transition: none;
  }
}
</style>
