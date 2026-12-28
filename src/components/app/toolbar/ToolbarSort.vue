<template>
  <DeckSortPicker
    :compact="compact"
    :labeled="labeled"
    :model-value="items.sortBy == null ? '' : String(items.sortBy)"
    :items="fieldItems"
    :direction="items.sortDir === 'asc' ? 'asc' : 'desc'"
    :disabled="!items.isFiltersLoaded"
    @update:model-value="sort"
    @toggle-direction="toggleDir"
  />
</template>

<script setup lang="ts">
import {computed, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import DeckSortPicker from '@/components/elements/DeckSortPicker.vue'
import {pickerOption, type PickerEntry} from '@/utils/pagePickerField'
import {useItemsPageCommands} from '@/composable/itemsPageCommands'
import {getCurrentMediaType, matchesMediaTypeFilter} from '@/utils/mediaType'
import {
  buildGroupedSortItems,
  getAllSortParams,
  getSortParamLabel,
  isSortGroupDivider,
  isSortGroupHeader,
  isSortParamItem,
} from '@/utils/mediaSortFilter'

defineProps<{compact?: boolean; labeled?: boolean}>()

const itemsStore = useItemsStore()
const appStore = useAppStore()
const pageCommands = useItemsPageCommands()
const {t} = useI18n()

const items = computed(() => itemsStore)
const env = computed(() => itemsStore.environment)

const currentMediaType = computed(() =>
  getCurrentMediaType(appStore.mediaTypes, env.value.media_type_id),
)

const itemsType = computed(() => items.value.type as 'media' | 'tag')

const sortParams = computed(() => {
  return getAllSortParams(
    itemsType.value,
    currentMediaType.value,
    items.value.safeAssigned,
  ).filter((param) =>
    param.types.includes(itemsType.value) &&
    (!('media_types' in param) || matchesMediaTypeFilter(param, currentMediaType.value))
  )
})

const sortParamsGrouped = computed(() =>
  buildGroupedSortItems(sortParams.value, itemsType.value, currentMediaType.value).map((item) => {
    if (isSortParamItem(item)) {
      return {
        ...item,
        title: getSortParamLabel(item, t),
      }
    }
    if (isSortGroupHeader(item)) {
      return {
        ...item,
        title: getGroupText(item.header),
        param: `header:${item.header}`,
      }
    }
    return {
      ...item,
      title: '',
      param: 'divider',
    }
  }),
)

const getGroupText = (group?: string) =>
  t(`filters.groups.${group}`, group || '')

const fieldItems = computed<PickerEntry[]>(() =>
  sortParamsGrouped.value.map((item): PickerEntry => {
    // Headers/dividers also carry a synthetic `param`, so they must be checked before options.
    if (isSortGroupHeader(item)) {
      return {kind: 'header', value: item.param, title: item.title}
    }
    if (isSortGroupDivider(item)) {
      return {kind: 'divider', value: item.param, title: ''}
    }
    return pickerOption(String((item as {param: string | number}).param), (item as {title: string}).title, (item as {icon?: string}).icon)
  }),
)

const normalizeSortBy = () => {
  if (!items.value.isFiltersLoaded) return

  const allowed = sortParams.value.map((param) => String(param.param))
  const currentSortBy = items.value.sortBy == null ? '' : String(items.value.sortBy)

  if (currentSortBy && currentSortBy !== 'shuffle' && !allowed.includes(currentSortBy)) {
    const fallback = allowed.includes('createdAt') ? 'createdAt' : allowed[0]
    if (fallback && fallback !== currentSortBy) {
      itemsStore.setSortBy(fallback)
      pageCommands.setSortBy(fallback)
    }
  }
}

watch(sortParams, normalizeSortBy)
watch(() => items.value.isFiltersLoaded, normalizeSortBy)

function toggleDir() {
  const dir = items.value.sortDir === 'asc' ? 'desc' : 'asc'
  itemsStore.setSortDir(dir)
  pageCommands.setSortDir(dir)
}

function sort(param: string | number) {
  const nextSortBy = String(param)
  if (nextSortBy.startsWith('header:') || nextSortBy === 'divider') return

  if (String(items.value.sortBy) === nextSortBy) {
    toggleDir()
    return
  }

  itemsStore.setSortBy(nextSortBy)
  pageCommands.setSortBy(nextSortBy)
}
</script>
