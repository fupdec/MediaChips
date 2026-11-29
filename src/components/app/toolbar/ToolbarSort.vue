<template>
  <v-menu
    v-if="iconMode"
    v-model="menuOpen"
    :close-on-content-click="false"
    location="bottom"
    :transition="false"
    :content-class="panelMode ? 'filters-picker-menu' : undefined"
  >
    <template #activator="{ props: activatorProps }">
      <v-btn
        v-bind="activatorProps"
        color="primary"
        variant="tonal"
        size="small"
        icon
        :disabled="!items.isFiltersLoaded"
        v-tooltip:top="selectionLabel"
      >
        <v-icon size="18">
          {{
            items.sortDir === 'asc'
              ? 'mdi-sort-ascending'
              : 'mdi-sort-descending'
          }}
        </v-icon>
      </v-btn>
    </template>

    <template v-if="panelMode">
      <v-btn
        block
        variant="text"
        color="primary"
        size="small"
        class="mb-1"
        :prepend-icon="items.sortDir === 'asc' ? 'mdi-sort-ascending' : 'mdi-sort-descending'"
        @click="toggleDir"
      >
        {{ t('filters.change_direction') }}
      </v-btn>
      <PickerPanel
        show-search
        :items="fieldItems"
        :model-value="String(items.sortBy)"
        :direction="items.sortDir === 'asc' ? 'asc' : 'desc'"
        @select="sortFromMenu"
      />
    </template>

    <v-list
      v-else
      density="compact"
      class="toolbar-sort-menu"
      max-height="360"
    >
      <v-list-item
        color="primary"
        density="compact"
        @click="toggleDir"
      >
        <template #prepend>
          <v-icon size="small">
            {{
              items.sortDir === 'asc'
                ? 'mdi-sort-ascending'
                : 'mdi-sort-descending'
            }}
          </v-icon>
        </template>
        <v-list-item-title>{{ t('filters.change_direction') }}</v-list-item-title>
      </v-list-item>

      <v-divider class="my-1"/>

      <template
        v-for="(item, index) in sortParamsGrouped"
        :key="index"
      >
        <v-list-subheader v-if="isSortGroupHeader(item)">
          {{ getGroupText(item.header) }}
        </v-list-subheader>

        <v-divider v-else-if="isSortGroupDivider(item)"/>

        <v-list-item
          v-else-if="isSortParamItem(item)"
          :active="isActiveSortParam(item)"
          color="primary"
          density="compact"
          @click="sortFromMenu(item.param)"
        >
          <template #title>
            <div class="text-body-2 py-1">
              <v-icon
                :icon="`mdi-${item.icon}`"
                size="small"
              />
              <span class="pl-4">{{ getSortParamText(item) }}</span>
            </div>
          </template>
          <template
            v-if="isActiveSortParam(item)"
            #append
          >
            <v-icon size="small">
              {{
                items.sortDir === 'asc'
                  ? 'mdi-sort-ascending'
                  : 'mdi-sort-descending'
              }}
            </v-icon>
          </template>
        </v-list-item>
      </template>
    </v-list>
  </v-menu>

  <PagePickerField
    v-else
    :model-value="items.sortBy"
    :items="fieldItems"
    :direction="items.sortDir === 'asc' ? 'asc' : 'desc'"
    :placeholder="t('filters.sort_by')"
    :disabled="!items.isFiltersLoaded"
    @update:model-value="sort"
    @toggle-direction="toggleDir"
  />
</template>

<script setup lang="ts">
import {computed, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useDisplay} from 'vuetify'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import PickerPanel from '@/components/elements/PickerPanel.vue'
import PagePickerField from '@/components/elements/PagePickerField.vue'
import {PICKER_PANEL_THRESHOLD, pickerOption, type PickerEntry} from '@/utils/pagePickerField'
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

const props = defineProps({
  deck: {
    type: Boolean,
    default: false,
  },
})

const itemsStore = useItemsStore()
const appStore = useAppStore()
const pageCommands = useItemsPageCommands()
const {t} = useI18n()
const {smAndDown} = useDisplay()
const menuOpen = ref(false)

const items = computed(() => itemsStore)
const env = computed(() => itemsStore.environment)
const iconMode = computed(() => props.deck && smAndDown.value)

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

const getSortParamText = (raw: unknown) =>
  isSortParamItem(raw) ? getSortParamLabel(raw, t) : ''

const selectionLabel = computed(() => {
  const current = sortParams.value.find((param) => String(param.param) === String(items.value.sortBy))
  if (!current) return t('filters.sort_by')
  return getSortParamLabel(current, t) || t('filters.sort_by')
})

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

const panelMode = computed(() =>
  fieldItems.value.filter((item) => item.kind === 'option').length >= PICKER_PANEL_THRESHOLD,
)

const isActiveSortParam = (raw: unknown) =>
  isSortParamItem(raw) && String(raw.param) === String(items.value.sortBy)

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

function sortFromMenu(param: string | number) {
  sort(param)
  menuOpen.value = false
}
</script>

<style scoped lang="scss">
.toolbar-sort-menu {
  min-width: 220px;
}
</style>
