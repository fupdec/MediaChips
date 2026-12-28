<template>
  <v-menu
    v-if="compact"
    v-model="menuOpen"
    :close-on-content-click="!panelMode"
    location="bottom"
    :transition="false"
    :content-class="panelMode ? 'filters-picker-menu' : undefined"
  >
    <template #activator="{ props: activatorProps }">
      <v-btn
        v-bind="activatorProps"
        :color="labeled && isOff ? undefined : 'primary'"
        :variant="isOff ? (labeled ? 'text' : 'tonal') : 'flat'"
        :size="labeled ? undefined : 'small'"
        :icon="isOff && !labeled"
        :rounded="labeled ? 'xl' : undefined"
        :class="{'toolbar-group-by-compact': !isOff && !labeled}"
        :disabled="!itemsStore.isFiltersLoaded"
        :aria-label="activatorLabel"
        v-tooltip:top="activatorLabel"
      >
        <v-icon size="18" :start="labeled">mdi-{{ selectionIcon }}</v-icon>
        <span v-if="labeled" class="toolbar-group-by-label">{{ isOff ? t('items.group_by') : activeLabel }}</span>
        <span
          v-else-if="!isOff"
          class="toolbar-group-by-compact__label"
        >{{ activeLabel }}</span>
      </v-btn>
    </template>

    <PickerPanel
      v-if="panelMode"
      show-search
      :items="pickerItems"
      :model-value="activeValue"
      @select="updateGroupBy"
    />

    <v-list
      v-else
      density="compact"
      class="toolbar-group-by-menu"
      max-height="360"
    >
      <template
        v-for="(item, index) in groupedOptions"
        :key="index"
      >
        <v-list-subheader v-if="isGroupByGroupHeader(item)">
          {{ getGroupText(item.header) }}
        </v-list-subheader>

        <v-divider v-else-if="isGroupByGroupDivider(item)" />

        <v-list-item
          v-else-if="isGroupByMenuOption(item)"
          :active="activeValue === item.value"
          color="primary"
          density="compact"
          @click="updateGroupBy(item.value)"
        >
          <template #title>
            <div class="text-body-2 py-1">
              <v-icon
                :icon="`mdi-${item.icon}`"
                size="small"
              />
              <span class="pl-4">{{ getOptionLabel(item) }}</span>
            </div>
          </template>
        </v-list-item>
      </template>
    </v-list>
  </v-menu>

  <PagePickerField
    v-else
    :model-value="activeValue"
    :items="pickerItems"
    :deck="false"
    :label="t('items.group_by')"
    :disabled="!itemsStore.isFiltersLoaded"
    @update:model-value="updateGroupBy(String($event))"
  />
</template>

<script setup lang="ts">
import {computed, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import PickerPanel from '@/components/elements/PickerPanel.vue'
import PagePickerField from '@/components/elements/PagePickerField.vue'
import {PICKER_PANEL_THRESHOLD, pickerOption, type PickerEntry} from '@/utils/pagePickerField'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {useDeckMenu} from '@/composable/useDeckControlsInAppBar'
import {useItemsPageCommands} from '@/composable/itemsPageCommands'
import {getMetaName} from '@/utils/metaI18n'
import {getCurrentMediaType} from '@/utils/mediaType'
import {
  normalizeItemsGroupBy,
  parseGroupBySetting,
  serializeGroupBySetting,
  type ItemsGroupBy,
} from '@/utils/itemsGroupBy'
import {
  BASE_GROUP_BY_OPTIONS,
  buildGroupedGroupByItems,
  filterGroupByOptions,
  isGroupByGroupDivider,
  isGroupByGroupHeader,
  isGroupByMenuOption,
  type GroupByMenuOption,
} from '@/utils/itemsGroupByMenu'

defineProps({
  compact: {
    type: Boolean,
    default: false,
  },
  /** The compact button always shows its label (wide app bar). */
  labeled: {
    type: Boolean,
    default: false,
  },
})

const itemsStore = useItemsStore()
const appStore = useAppStore()
const pageCommands = useItemsPageCommands()
const {t} = useI18n()

const menuOpen = useDeckMenu()

const currentMediaType = computed(() => {
  if (itemsStore.type !== 'media') return null
  return getCurrentMediaType(appStore.mediaTypes, itemsStore.environment?.media_type_id)
})

const pinnedMetaOptions = computed(() => {
  const usePinnedMetaId = itemsStore.type === 'tag'
  const seen = new Set<number>()

  return itemsStore.sortedAssigned
    .map((row) => {
      const meta = row.meta
      const id = Number(
        usePinnedMetaId
          ? (row.pinnedMetaId ?? meta?.id)
          : (row.metaId ?? meta?.id),
      )
      if (!Number.isFinite(id) || !meta || seen.has(id)) return null
      seen.add(id)
      return {
        groupBy: 'pinnedMeta' as const,
        metaId: id,
        icon: meta.icon || 'tag',
        label: getMetaName(meta, t) || meta.name || String(id),
      }
    })
    .filter((row): row is {
      groupBy: 'pinnedMeta'
      metaId: number
      icon: string
      label: string
    } => row != null)
})

const flatOptions = computed(() =>
  filterGroupByOptions(
    [...BASE_GROUP_BY_OPTIONS, ...pinnedMetaOptions.value],
    itemsStore.type,
    currentMediaType.value,
  ),
)

const groupedOptions = computed(() => buildGroupedGroupByItems(flatOptions.value))

const pickerItems = computed<PickerEntry[]>(() =>
  groupedOptions.value.map((item): PickerEntry => {
    if (isGroupByGroupHeader(item)) {
      return {kind: 'header', value: `header:${item.header}`, title: getGroupText(item.header)}
    }
    if (isGroupByGroupDivider(item)) return {kind: 'divider', value: 'divider', title: ''}
    const option = item as GroupByMenuOption
    return pickerOption(option.value, getOptionLabel(option), option.icon)
  }),
)

const panelMode = computed(() =>
  pickerItems.value.filter((item) => item.kind === 'option').length >= PICKER_PANEL_THRESHOLD,
)

const activeValue = computed(() =>
  serializeGroupBySetting(
    normalizeItemsGroupBy(itemsStore.groupBy),
    itemsStore.groupByMetaId,
  ),
)

const isOff = computed(() => activeValue.value === 'none')

const activeOption = computed(() =>
  flatOptions.value.find((option) => option.value === activeValue.value)
    || flatOptions.value[0],
)

const selectionIcon = computed(() => activeOption.value?.icon || 'format-list-bulleted')

const activeLabel = computed(() => {
  if (!activeOption.value) return t('items.group_by')
  return getOptionLabel(activeOption.value)
})

const activatorLabel = computed(() => (
  isOff.value
    ? t('items.group_by')
    : `${t('items.group_by')}: ${activeLabel.value}`
))

const getGroupText = (group?: string) =>
  t(`filters.groups.${group}`, group || '')

function getOptionLabel(option: GroupByMenuOption) {
  if (option.label) return option.label
  if (option.textKey) return t(option.textKey)
  return option.value
}

function emitGroupBy(groupBy: ItemsGroupBy, metaId: number | null = null) {
  itemsStore.updateMultiple({
    groupBy,
    groupByMetaId: groupBy === 'pinnedMeta' ? metaId : null,
    groups: [],
  })
  pageCommands.setGroupBy(serializeGroupBySetting(groupBy, metaId))
}

function updateGroupBy(val: string | null) {
  if (val == null) return
  if (val.startsWith('header:') || val === 'divider') return
  const parsed = parseGroupBySetting(val)
  emitGroupBy(parsed.groupBy, parsed.metaId)
  menuOpen.value = false
}

watch(
  flatOptions,
  (options) => {
    if (!itemsStore.isFiltersLoaded) return
    if (!options.length) return
    if (activeValue.value === 'none') return
    if (options.some((option) => option.value === activeValue.value)) return

    const active = normalizeItemsGroupBy(itemsStore.groupBy)

    // Pinned meta options appear after assigned meta loads — do not clear early.
    if (active === 'pinnedMeta') {
      const hasAssigned = Array.isArray(itemsStore.assigned) && itemsStore.assigned.length > 0
      if (!hasAssigned) return
      const pinned = options.find((option) => option.groupBy === 'pinnedMeta')
      if (pinned?.metaId != null) emitGroupBy('pinnedMeta', pinned.metaId)
      else emitGroupBy('none')
      return
    }

    // Only clear base modes that are invalid for this page / media type.
    const stillSupported = filterGroupByOptions(
      BASE_GROUP_BY_OPTIONS,
      itemsStore.type,
      currentMediaType.value,
    ).some((option) => option.groupBy === active)
    if (!stillSupported) {
      emitGroupBy('none')
    }
  },
)
</script>

<style scoped lang="scss">
.toolbar-group-by-label {
  max-width: 180px;
  overflow: hidden;
  text-overflow: ellipsis;
}

.toolbar-group-by-compact {
  max-width: 160px;
  padding-inline: 10px !important;

  &__label {
    margin-left: 6px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 0.75rem;
    font-weight: 500;
    line-height: 1;
  }
}
</style>
