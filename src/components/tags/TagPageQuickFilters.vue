<template>
  <div
    v-if="shouldShow"
    class="tag-quick-filters"
  >
    <div class="tag-quick-filters__shell">
      <button
        type="button"
        class="tag-quick-filters__chrome"
        :aria-expanded="expanded"
        :disabled="loading"
        :aria-busy="loading"
        @click="toggleExpanded"
      >
        <div class="tag-quick-filters__chrome-start">
          <v-icon
            size="18"
            icon="mdi-filter-outline"
          />
          <span class="tag-quick-filters__chrome-title">{{ t('tags.quick_filters') }}</span>
          <v-chip
            v-if="activeChipsCount > 0"
            size="x-small"
            color="primary"
            variant="flat"
            class="tag-quick-filters__active-count"
          >
            {{ activeChipsCount }}
          </v-chip>
          <v-tooltip location="top">
            <template #activator="{ props: tipProps }">
              <v-btn
                v-bind="tipProps"
                icon
                variant="text"
                size="x-small"
                :aria-label="t('tags.quick_filters_hint')"
                @click.stop
              >
                <v-icon size="16">mdi-help-circle-outline</v-icon>
              </v-btn>
            </template>
            <span>{{ t('tags.quick_filters_hint') }}</span>
          </v-tooltip>
        </div>

        <span class="tag-quick-filters__toggle">
          <v-progress-circular
            v-if="loading"
            indeterminate
            color="primary"
            :size="24"
            :width="2"
            :aria-label="t('tags.quick_filters_loading')"
          />
          <v-icon class="tag-quick-filters__chevron" size="18">
            {{ expanded ? 'mdi-chevron-up' : 'mdi-chevron-down' }}
          </v-icon>
        </span>
      </button>

      <div
        v-if="!expanded && activeSummaryChips.length > 0"
        class="tag-quick-filters__summary"
        @click.stop
      >
        <span
          v-for="entry in activeSummaryChips"
          :key="`${entry.metaId}-${entry.chip.id}`"
          class="tag-quick-filters__chip-wrap tag-quick-filters__chip-wrap--active"
          :class="{'tag-quick-filters__chip-wrap--label': entry.chip.label}"
        >
          <v-chip
            size="small"
            filter
            :label="entry.chip.label"
            :variant="entry.chip.variant"
            :color="entry.chip.color"
            :style="entry.chip.textColor ? { color: entry.chip.textColor } : undefined"
            prepend-icon="mdi-check"
            :class="[entry.chip.className, 'active-chip px-2']"
            closable
            close-icon="mdi-close"
            @click="toggleChip(entry.metaId, entry.chip.id)"
            @click:close.stop="toggleChip(entry.metaId, entry.chip.id)"
            @contextmenu.prevent.stop="onChipContextMenu($event, entry.group, entry.chip)"
            @mouseover.stop="onChipHover($event, entry.metaId, entry.chip.id)"
            @mouseleave.stop="hideHoverImage()"
          >
            {{ entry.chip.name }}
          </v-chip>
        </span>
      </div>

      <v-expand-transition>
        <div
          v-if="expanded && !loading && groups.length > 0"
          class="tag-quick-filters__body"
        >
          <div
            v-for="(group, groupIndex) in groups"
            :key="group.metaId"
            class="tag-quick-filters__group"
          >
            <div
              class="tag-quick-filters__group-label"
              :class="{'tag-quick-filters__group-label--first': groupIndex === 0}"
            >
              <v-icon size="small" class="mr-1">mdi-{{ group.meta.icon || 'tag' }}</v-icon>
              <span>{{ group.meta.name }}</span>
            </div>
            <div class="tag-quick-filters__chips">
              <span
                v-for="chip in group.chips"
                :key="chip.id"
                class="tag-quick-filters__chip-wrap"
                :class="{
                  'tag-quick-filters__chip-wrap--active': isSelected(group.metaId, chip.id),
                  'tag-quick-filters__chip-wrap--label': chip.label,
                }"
              >
                <v-chip
                  :size="isSelected(group.metaId, chip.id) ? 'large' : 'small'"
                  filter
                  :label="chip.label"
                  :variant="chip.variant"
                  :color="chip.color"
                  :style="chip.textColor ? { color: chip.textColor } : undefined"
                  :prepend-icon="isSelected(group.metaId, chip.id) ? 'mdi-check' : undefined"
                  :class="[
                    chip.className,
                    isSelected(group.metaId, chip.id) ? 'active-chip px-3' : 'px-2',
                  ]"
                  :disabled="chip.id === pageTagId"
                  @click="toggleChip(group.metaId, chip.id)"
                  @contextmenu.prevent.stop="onChipContextMenu($event, group, chip)"
                  @mouseover.stop="onChipHover($event, group.metaId, chip.id)"
                  @mouseleave.stop="hideHoverImage()"
                >
                  {{ chip.name }}
                </v-chip>
              </span>
            </div>
          </div>
        </div>
      </v-expand-transition>
    </div>
  </div>
</template>

<script setup lang="ts">
import {computed, nextTick, onBeforeUnmount, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {useSettingsStore} from '@/stores/settings'
import {typedApi} from '@/services/typedApi'
import {getFilterObject, getTagChipTextColor} from '@/services/formatUtils'
import {useItemsPageCommands} from '@/composable/itemsPageCommands'
import {TAG_PAGE_QUICK_FILTER_NOTE} from '@/constants/tagPageQuickFilter'
import {hideHoverImage, showHoverImage} from '@/services/hoverService'
import {resolveTagChipColor} from '@shared/tagChipColor'
import {toChipVariant, type ChipVariant} from '@/utils/chipVariant'
import {isNearWhiteColor} from '@/utils/headerColorUtils'
import {useRouter} from 'vue-router'
import {useContextMenu} from '@/stores/contextMenu'
import {useDialogsStore} from '@/stores/dialogs'
import {useSessionFocusStore} from '@/stores/sessionFocus'
import {useSessionFocusActions} from '@/composable/useSessionFocusActions'
import {reloadTabsCatalog} from '@/composable/appCatalogs'
import {loadTagForHover} from '@/services/tagHoverCache'
import {copyToClipboard} from '@/utils/copyToClipboard'
import {anchorRectFromEvent} from '@/components/app/contextMenuDetail'
import type {ContextMenuEntry, Meta} from '@/types/stores'

interface CooccurringTag {
  id: number
  name: string
  metaId: number
  color: string | null
}

interface QuickFilterChip {
  id: number
  name: string
  label: boolean | undefined
  variant: ChipVariant
  color: string | undefined
  textColor: string | undefined
  className: string | undefined
}

interface QuickFilterGroup {
  metaId: number
  meta: Meta
  chips: QuickFilterChip[]
}

const props = defineProps<{
  tagId: number
  mediaTypeId: number | null
  pageTagId: number
}>()

const {t} = useI18n()
const appStore = useAppStore()
const itemsStore = useItemsStore()
const settingsStore = useSettingsStore()
const pageCommands = useItemsPageCommands()
const router = useRouter()
const contextMenuStore = useContextMenu()
const dialogsStore = useDialogsStore()
const sessionFocusStore = useSessionFocusStore()
const {toggleInTray} = useSessionFocusActions()

const tags = ref<CooccurringTag[]>([])
const selections = ref<Record<number, number[]>>({})
const loadToken = ref(0)
const loading = ref(false)
const loaded = ref(false)
const applyingFilters = ref(false)
const expandedStorageKey = 'tag-page.quick-filters.expanded'
const expanded = ref(localStorage.getItem(expandedStorageKey) !== 'false')

const shouldShow = computed(() => Boolean(props.tagId) && props.mediaTypeId != null)

function toggleExpanded(): void {
  if (loading.value) return
  expanded.value = !expanded.value
  localStorage.setItem(expandedStorageKey, String(expanded.value))
  if (expanded.value && !loaded.value) void loadTags()
}

const defaultChipVariant = computed((): ChipVariant =>
  toChipVariant(settingsStore.default_meta_chip_variant) ?? 'flat',
)

const groups = computed((): QuickFilterGroup[] => {
  const byMeta = new Map<number, CooccurringTag[]>()
  for (const tag of tags.value) {
    const metaId = Number(tag.metaId)
    if (!Number.isFinite(metaId)) continue
    const list = byMeta.get(metaId) || []
    list.push(tag)
    byMeta.set(metaId, list)
  }

  const result: QuickFilterGroup[] = []
  for (const [metaId, chips] of byMeta) {
    const meta = appStore.meta.find((entry) => Number(entry.id) === metaId)
    if (!meta) continue

    result.push({
      metaId,
      meta,
      chips: chips.map((chip) => buildChip(chip, meta)),
    })
  }

  result.sort((a, b) => {
    const orderA = Number(a.meta.order) || 0
    const orderB = Number(b.meta.order) || 0
    if (orderA !== orderB) return orderA - orderB
    return String(a.meta.name || '').localeCompare(String(b.meta.name || ''))
  })

  return result
})

const activeChipsCount = computed(() =>
  Object.values(selections.value).reduce((sum, ids) => sum + ids.length, 0),
)

const activeSummaryChips = computed(() => {
  const result: Array<{metaId: number; group: QuickFilterGroup; chip: QuickFilterChip}> = []
  for (const group of groups.value) {
    for (const chip of group.chips) {
      if (!isSelected(group.metaId, chip.id)) continue
      result.push({metaId: group.metaId, group, chip})
    }
  }
  return result
})

function buildChip(tag: CooccurringTag, meta: Meta): QuickFilterChip {
  const variant = toChipVariant(meta.chipVariant) ?? defaultChipVariant.value
  const color = resolveTagChipColor(meta.color, tag.color)
  const colored = Boolean(color)
  const label = typeof meta.chipLabel === 'boolean' ? meta.chipLabel : undefined
  const light = colored && isNearWhiteColor(color)

  return {
    id: tag.id,
    name: tag.name,
    label,
    variant,
    color: colored ? color : undefined,
    textColor: colored ? getTagChipTextColor(color, variant) : undefined,
    className: [
      colored ? 'tag-chip--colored' : undefined,
      light ? 'tag-chip--light' : undefined,
    ].filter(Boolean).join(' ') || undefined,
  }
}

function isSelected(metaId: number, tagId: number): boolean {
  return (selections.value[metaId] || []).includes(tagId)
}

function clearSelections(): void {
  selections.value = {}
}

function selectionSignature(): string {
  return Object.entries(selections.value)
    .map(([metaId, ids]) => [Number(metaId), ids] as const)
    .filter((entry) => entry[1].length > 0)
    .sort((a, b) => a[0] - b[0])
    .map(([metaId, ids]) => `${metaId}:${[...ids].map(Number).sort((a, b) => a - b).join(',')}`)
    .join('|')
}

function storeQuickSignature(): string {
  const byMeta = new Map<number, number[]>()
  for (const filter of itemsStore.filters) {
    if (filter.note !== TAG_PAGE_QUICK_FILTER_NOTE || filter.removed) continue
    const metaId = Number(filter.param ?? filter.metaId)
    if (!Number.isFinite(metaId)) continue
    const ids = Array.isArray(filter.val)
      ? filter.val.map(Number).filter((id) => Number.isFinite(id))
      : []
    byMeta.set(metaId, ids)
  }
  return [...byMeta.entries()]
    .filter(([, ids]) => ids.length > 0)
    .sort((a, b) => a[0] - b[0])
    .map(([metaId, ids]) => `${metaId}:${[...ids].sort((a, b) => a - b).join(',')}`)
    .join('|')
}

function quickFiltersInSync(): boolean {
  return selectionSignature() === storeQuickSignature()
}

async function loadTags(): Promise<void> {
  const token = ++loadToken.value

  if (!props.tagId || props.mediaTypeId == null) return

  loading.value = true
  tags.value = []

  try {
    const res = await typedApi.getTagCooccurring(props.tagId, props.mediaTypeId)
    if (token !== loadToken.value) return
    tags.value = res.data || []

    const validIds = new Set(tags.value.map((tag) => tag.id))
    const next: Record<number, number[]> = {}
    for (const [metaId, ids] of Object.entries(selections.value)) {
      const kept = ids.filter((id) => validIds.has(id))
      if (kept.length) next[Number(metaId)] = kept
    }
    selections.value = next
    loaded.value = true
  } catch (error) {
    if (token !== loadToken.value) return
    console.warn('Failed to load co-occurring tags:', error)
    tags.value = []
  } finally {
    if (token === loadToken.value) {
      loading.value = false
    }
  }
}

function syncFiltersToStore(): void {
  const remaining = itemsStore.filters.filter(
    (filter) => filter.note !== TAG_PAGE_QUICK_FILTER_NOTE,
  )
  const quick = Object.entries(selections.value).flatMap(([metaIdStr, tagIds]) => {
    if (!tagIds.length) return []
    const metaId = Number(metaIdStr)
    return [getFilterObject({
      param: metaId,
      type: 'array',
      cond: 'in',
      lock: true,
      note: TAG_PAGE_QUICK_FILTER_NOTE,
      val: [...tagIds],
      metaId,
    })]
  })
  itemsStore.filters = [...remaining, ...quick]
}

/** Update store filters and reload the list — never call setFilters/getFilters (avoids loops). */
async function applyQuickFilters(): Promise<void> {
  if (applyingFilters.value) return
  if (quickFiltersInSync()) {
    syncFiltersToStore()
    return
  }

  applyingFilters.value = true
  try {
    syncFiltersToStore()
    itemsStore.updateState({key: 'page', value: 1})
    await nextTick()
    await Promise.resolve(pageCommands.reloadItems())
  } finally {
    await nextTick()
    applyingFilters.value = false
  }
}

async function toggleChip(metaId: number, tagId: number): Promise<void> {
  if (tagId === props.pageTagId) return

  const current = [...(selections.value[metaId] || [])]
  const index = current.indexOf(tagId)
  if (index > -1) current.splice(index, 1)
  else current.push(tagId)

  if (current.length) {
    selections.value = {...selections.value, [metaId]: current}
  } else {
    const next = {...selections.value}
    delete next[metaId]
    selections.value = next
  }

  await applyQuickFilters()
}

function onChipHover(event: MouseEvent, metaId: number, tagId: number): void {
  const meta = appStore.meta.find((entry) => Number(entry.id) === metaId)
  showHoverImage(event, metaId, tagId, 'tag', {
    imageAspectRatio: typeof meta?.imageAspectRatio === 'number'
      ? meta.imageAspectRatio
      : undefined,
  })
}

function tagPagePath(metaId: number, tagId: number): string {
  return `/tag?metaId=${metaId}&tagId=${tagId}&mediaTypeId=${props.mediaTypeId ?? ''}`
}

/** Tag actions for a co-occurring tag; the menu also shows that tag's card next to it. */
function onChipContextMenu(event: MouseEvent, group: QuickFilterGroup, chip: QuickFilterChip): void {
  hideHoverImage()
  const metaId = group.metaId
  const tagId = chip.id
  const color = tags.value.find((tag) => tag.id === tagId)?.color ?? null
  const inTray = sessionFocusStore.hasTag(tagId)
  const path = tagPagePath(metaId, tagId)

  const content: ContextMenuEntry[] = [
    {
      name: t('context_menu.edit_tag'),
      type: 'item',
      icon: 'pencil',
      action: () => {
        void loadTagForHover(metaId, tagId).then((tag) => {
          if (tag) dialogsStore.editTag(tag, group.meta)
        })
      },
    },
    {
      name: t('context_menu.copy_tag'),
      type: 'item',
      icon: 'content-copy',
      action: () => {
        void copyToClipboard(chip.name, {successText: t('common.copied')})
      },
    },
    {
      name: inTray ? t('session_focus.remove_from_tray') : t('session_focus.add_to_tray'),
      type: 'item',
      icon: inTray ? 'bullseye-arrow' : 'bullseye',
      action: () => {
        toggleInTray({
          tagId,
          metaId,
          name: chip.name,
          icon: group.meta.icon ? String(group.meta.icon) : null,
          color,
        })
      },
    },
    {type: 'divider'},
    {
      name: t('context_menu.open_page'),
      type: 'item',
      icon: 'open-in-app',
      disabled: path === router.currentRoute.value.fullPath,
      action: () => {
        void router.push(path)
      },
    },
    {
      name: t('context_menu.open_in_new_tab'),
      type: 'item',
      icon: 'tab',
      action: () => {
        typedApi.createTab({
          name: chip.name,
          icon: group.meta.icon,
          url: '/tag',
          tagId,
          mediaTypeId: props.mediaTypeId ?? undefined,
          metaId,
        })
          .then(() => reloadTabsCatalog())
          .catch((error) => console.error(error))
      },
    },
  ]

  contextMenuStore.showContextMenu({
    x: event.clientX,
    y: event.clientY,
    content,
    tagMeta: {id: tagId, metaId, name: chip.name},
    targetNestedTagId: tagId,
    anchorRect: anchorRectFromEvent(event),
  })
}

watch(
  () => [props.tagId, props.mediaTypeId] as const,
  (current, previous) => {
    if (previous && current.every((value, index) => value === previous[index])) return
    loadToken.value++
    loading.value = false
    loaded.value = false
    tags.value = []
    if (previous) {
      clearSelections()
      syncFiltersToStore()
    }
    if (expanded.value) void loadTags()
  },
  {immediate: true},
)

// After LayoutItems init resets filters from saved set, reinject selected quick filters once.
watch(
  () => itemsStore.isFiltersLoaded,
  async (loaded) => {
    if (!loaded || applyingFilters.value) return
    if (quickFiltersInSync()) return
    await applyQuickFilters()
  },
)

onBeforeUnmount(() => {
  loadToken.value++
  const hadQuick = itemsStore.filters.some(
    (filter) => filter.note === TAG_PAGE_QUICK_FILTER_NOTE,
  )
  clearSelections()
  syncFiltersToStore()
  if (hadQuick) {
    void Promise.resolve(pageCommands.reloadItems())
  }
})
</script>

<style scoped>
.tag-quick-filters__toggle {
  display: grid;
  place-items: center;
  width: 24px;
  height: 24px;
  flex: none;
}

.tag-quick-filters__toggle > * {
  grid-area: 1 / 1;
}

.tag-quick-filters__chrome:disabled {
  cursor: wait;
}
</style>
