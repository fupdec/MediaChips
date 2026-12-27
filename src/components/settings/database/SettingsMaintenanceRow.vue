<template>
  <div ref="root" class="maintenance-row" :class="{'maintenance-row--stacked': stacked}">
    <slot/>
  </div>
</template>

<script setup lang="ts">
import {onBeforeUnmount, onMounted, ref} from 'vue'

// Keep enough room for the icon, title and description beside the actions.
const MIN_DESCRIPTION_WIDTH = 320
const root = ref<HTMLElement>()
const stacked = ref(false)

let resizeObserver: ResizeObserver | undefined
let mutationObserver: MutationObserver | undefined
let observed = new Set<Element>()

function update() {
  const row = root.value
  if (!row) return
  const actions = row.querySelector<HTMLElement>(':scope > .maintenance-row__actions')
  if (!actions) {
    stacked.value = false
    return
  }

  if (resizeObserver) {
    const targets = new Set<Element>([row, actions, ...Array.from(actions.children)])
    for (const element of observed) {
      if (!targets.has(element)) resizeObserver.unobserve(element)
    }
    for (const element of targets) {
      if (!observed.has(element)) resizeObserver.observe(element)
    }
    observed = targets
  }

  const available = row.clientWidth
  if (!available) return

  const gap = parseFloat(getComputedStyle(actions).columnGap) || 0
  let actionsWidth = 0
  let count = 0
  for (const child of Array.from(actions.children) as HTMLElement[]) {
    const style = getComputedStyle(child)
    if (style.display === 'none' || style.position === 'absolute' || style.position === 'fixed') continue
    const width = Math.max(child.getBoundingClientRect().width, child.scrollWidth)
    if (!width) continue
    actionsWidth += width
    count++
  }
  if (count > 1) actionsWidth += gap * (count - 1)

  const columnGap = parseFloat(getComputedStyle(row).columnGap) || 0
  stacked.value = available < MIN_DESCRIPTION_WIDTH + columnGap + actionsWidth
}

onMounted(() => {
  if (typeof ResizeObserver !== 'undefined') {
    resizeObserver = new ResizeObserver(update)
  }
  const actions = root.value?.querySelector(':scope > .maintenance-row__actions')
  if (actions && typeof MutationObserver !== 'undefined') {
    mutationObserver = new MutationObserver(update)
    mutationObserver.observe(actions, {childList: true, subtree: true, characterData: true})
  }
  update()
})

onBeforeUnmount(() => {
  resizeObserver?.disconnect()
  mutationObserver?.disconnect()
  observed.clear()
})
</script>
