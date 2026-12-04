<template>
  <!-- Every action renders as a button; the row wraps and clips its later lines, and whatever
       landed there (did not fit) is hidden here and listed in the "more" menu instead. -->
  <div ref="rowRef" class="app-bar-overflow">
    <div
      v-for="action in actions"
      :key="action.id"
      class="app-bar-overflow__item"
      :class="{'app-bar-overflow__item--hidden': hiddenIds.has(action.id)}"
      :data-overflow-id="action.id"
      :inert="hiddenIds.has(action.id) || undefined"
    >
      <AppBarButton
        :action="() => void action.run()"
        :text="action.text"
        :icon="action.icon"
        :disabled="action.disabled"
      />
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
      <v-list-item
        v-for="action in hiddenActions"
        :key="action.id"
        :disabled="action.disabled"
        link
        :prepend-icon="`mdi-${action.icon}`"
        :title="action.text"
        @click="runFromMenu(action)"
      />
    </v-list>
  </v-menu>
</template>

<script setup lang="ts">
import {computed, nextTick, onBeforeUnmount, onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import AppBarButton from '@/components/app/appbar/AppBarButton.vue'
import {findOverflowedIds, type AppBarOverflowAction} from '@/components/app/appbar/overflowActions'

const {actions} = defineProps<{
  actions: AppBarOverflowAction[]
}>()

const {t} = useI18n()

const rowRef = ref<HTMLElement | null>(null)
const hiddenIds = ref<Set<string>>(new Set())
const menuOpen = ref(false)

const hiddenActions = computed(() => actions.filter(action => hiddenIds.value.has(action.id)))

function runFromMenu(action: AppBarOverflowAction): void {
  menuOpen.value = false
  void action.run()
}

function measure(): void {
  const row = rowRef.value
  if (!row) return
  const rowRect = row.getBoundingClientRect()
  const items = Array.from(row.querySelectorAll<HTMLElement>(':scope > [data-overflow-id]'))
    .map(el => {
      const rect = el.getBoundingClientRect()
      return {id: el.dataset.overflowId ?? '', top: rect.top, left: rect.left, right: rect.right}
    })
  const next = new Set(findOverflowedIds(rowRect, items))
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
  for (const el of rowRef.value.querySelectorAll(':scope > [data-overflow-id]')) observer.observe(el)
}

onMounted(() => {
  if (typeof ResizeObserver !== 'undefined') {
    observer = new ResizeObserver(() => measure())
    observeAll()
  }
  measure()
})

watch(() => actions.map(action => action.id).join('|'), async () => {
  await nextTick()
  observeAll()
  measure()
})

onBeforeUnmount(() => {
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
