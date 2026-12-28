<template>
  <!-- Every action renders as a button; the row wraps and clips its later lines, and whatever
       landed there (did not fit) is hidden here and listed in the "more" menu instead. -->
  <div v-show="!menuOnly" ref="rowRef" class="app-bar-overflow">
    <div
      v-for="action in actions"
      :key="action.id"
      class="app-bar-overflow__item"
      :class="{'app-bar-overflow__item--hidden': hiddenIds.has(action.id)}"
      :data-overflow-id="action.id"
      :inert="hiddenIds.has(action.id) || undefined"
    >
      <AppBarButton
        :action="() => { if (!action.menu) void action.run?.() }"
        :text="action.text"
        :icon="action.icon"
        :disabled="action.disabled"
      />
      <!-- The item box is the activator: the button's click bubbles up to it. -->
      <v-menu
        v-if="action.menu && !action.disabled"
        activator="parent"
        location="bottom start"
        :transition="false"
      >
        <v-list
          density="compact"
          class="context-menu"
          :lines="false"
          nav
          rounded="lg"
          min-width="200"
        >
          <template v-for="(entry, index) in action.menu" :key="isMenuHeader(entry) ? `h${index}` : entry.id">
            <v-list-subheader v-if="isMenuHeader(entry)">{{ entry.header }}</v-list-subheader>
            <v-list-item
              v-else
              :disabled="entry.disabled"
              link
              :prepend-icon="`mdi-${entry.icon}`"
              :title="entry.text"
              :subtitle="entry.disabled ? entry.hint : undefined"
              @click="void entry.run()"
            />
          </template>
        </v-list>
      </v-menu>
    </div>
  </div>

  <v-menu
    v-if="hiddenActions.length > 0"
    v-model="menuOpen"
    location="bottom end"
    :transition="false"
    content-class="app-bar-more-menu"
  >
    <template #activator="{ props: menuProps }">
      <v-btn
        v-bind="menuProps"
        icon
        variant="text"
        class="app-bar-overflow__more"
        :aria-label="t('appbar.buttons.more')"
      >
        <v-icon>mdi-dots-horizontal</v-icon>
        <v-tooltip activator="parent" location="bottom">{{ t('appbar.buttons.more') }}</v-tooltip>
      </v-btn>
    </template>

    <v-list
      density="compact"
      class="context-menu"
      :lines="false"
      nav
      rounded="lg"
      min-width="180"
    >
      <template v-for="(entry, index) in hiddenEntries" :key="isMenuHeader(entry) ? `h${index}` : entry.id">
        <v-list-subheader v-if="isMenuHeader(entry)">{{ entry.header }}</v-list-subheader>
        <v-list-item
          v-else
          :disabled="entry.disabled"
          link
          :prepend-icon="`mdi-${entry.icon}`"
          :title="entry.text"
          :subtitle="entry.disabled ? entry.hint : undefined"
          @click="runFromMenu(entry)"
        />
      </template>
    </v-list>
  </v-menu>
</template>

<script setup lang="ts">
import {computed, nextTick, onBeforeUnmount, onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import AppBarButton from '@/components/app/appbar/AppBarButton.vue'
import {
  findOverflowedIds,
  flattenForMoreMenu,
  visibleRowWidth,
  isMenuHeader,
  type AppBarOverflowAction,
  type AppBarOverflowMenuEntry,
} from '@/components/app/appbar/overflowActions'

const {actions, menuOnly} = defineProps<{
  menuOnly?: boolean
  actions: AppBarOverflowAction[]
}>()

const {t} = useI18n()

const rowRef = ref<HTMLElement | null>(null)
const hiddenIds = ref<Set<string>>(new Set())
const menuOpen = ref(false)

const hiddenActions = computed(() => menuOnly ? actions : actions.filter(action => hiddenIds.value.has(action.id)))
const hiddenEntries = computed(() => flattenForMoreMenu(hiddenActions.value))

function runFromMenu(entry: Exclude<AppBarOverflowMenuEntry, {header: string}>): void {
  menuOpen.value = false
  void entry.run()
}

function measure(): void {
  const row = rowRef.value
  if (!row) return
  // Measure with the room the header would give the whole row, then keep only what the visible
  // buttons need: the hidden ones still count in the row's own width and would otherwise leave
  // an empty gap before the "more" button. Both happen in one task, so nothing flickers.
  const cap = row.style.maxWidth
  row.style.maxWidth = ''
  const rowRect = row.getBoundingClientRect()
  const items = Array.from(row.querySelectorAll<HTMLElement>(':scope > [data-overflow-id]'))
    .map(el => {
      const rect = el.getBoundingClientRect()
      return {id: el.dataset.overflowId ?? '', top: rect.top, left: rect.left, right: rect.right}
    })
  const next = new Set(findOverflowedIds(rowRect, items))
  const width = visibleRowWidth(rowRect, items, next)
  const nextCap = width == null ? '' : `${Math.ceil(width)}px`
  row.style.maxWidth = nextCap === cap ? cap : nextCap
  const prev = hiddenIds.value
  if (next.size === prev.size && [...next].every(id => prev.has(id))) return
  hiddenIds.value = next
}

// Row width follows the free space in the header; item widths follow labels and the breakpoint.
let observer: ResizeObserver | null = null

function observeAll(): void {
  if (!observer || !rowRef.value) return
  observer.disconnect()
  observer.observe(rowRef.value)
  // The row is capped to its visible buttons, so it no longer grows with the window by itself:
  // a wider header is the cue to check whether hidden buttons fit again.
  observer.observe(rowRef.value.closest('.app-header') ?? document.body)
  // The tabs leaving or joining the row change only the buttons' part of the header.
  const container = rowRef.value.closest('.app-bar-container')
  if (container) observer.observe(container)
  // Same for the control deck's buttons coming to the header and leaving it.
  const deckHost = rowRef.value.closest('.app-header')?.querySelector('.app-header__deck')
  if (deckHost) observer.observe(deckHost)
  for (const el of rowRef.value.querySelectorAll(':scope > [data-overflow-id]')) observer.observe(el)
}

onMounted(() => {
  if (typeof ResizeObserver !== 'undefined') {
    observer = new ResizeObserver(() => measure())
    observeAll()
  }
  measure()
  remeasureWhenSettled()
})

watch(() => actions.map(action => action.id).join('|'), async () => {
  await nextTick()
  observeAll()
  measure()
})

// Later layout changes the observers may not report as a size change of the row: the "more"
// button appearing or leaving, labels and disabled states updating after a page loads. One
// more pass once the frame has settled keeps the row capped to what is actually visible.
let settleFrame = 0
function remeasureWhenSettled(): void {
  if (typeof requestAnimationFrame !== 'function') return
  cancelAnimationFrame(settleFrame)
  settleFrame = requestAnimationFrame(() => measure())
}

watch(
  () => [hiddenIds.value.size, actions.map(action => `${action.text}|${action.disabled ? 1 : 0}`).join('\n')],
  async () => {
    await nextTick()
    remeasureWhenSettled()
  },
)

onBeforeUnmount(() => {
  if (typeof cancelAnimationFrame === 'function') cancelAnimationFrame(settleFrame)
  observer?.disconnect()
  observer = null
})
</script>

<style scoped lang="scss">
.app-bar-overflow {
  display: flex;
  flex: 0 1 auto;
  flex-wrap: wrap;
  align-items: center;
  align-content: flex-start;
  gap: var(--app-header-gap, 4px);
  min-width: 0;
  height: var(--app-header-btn, 34px);
  overflow: hidden;
}

.app-bar-overflow__item {
  display: flex;
  align-items: center;
  flex: none;
  height: var(--app-header-btn, 34px);

  /* AppBarButton carries an ml-1 utility; spacing comes from the row gap. */
  > :deep(.v-btn) {
    margin-inline: 0 !important;
  }
}

.app-bar-overflow__item--hidden {
  visibility: hidden;
}
</style>
