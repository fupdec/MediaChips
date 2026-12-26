<template>
  <div v-if="savedFilters.length" :key="route.fullPath + 'sf'" class="sf-chips d-flex flex-wrap align-center">
    <span v-if="label" class="sf-chips__label">{{ label }}</span>
    <v-chip
      v-for="sf in savedFilters"
      :key="sf.id"
      @click="activate(sf)"
      @contextmenu.prevent.stop="showContextMenu($event, sf)"
      class="ma-1"
      variant="tonal"
      color="primary"
    >
      <v-icon start>mdi-{{ sf.icon || 'bookmark' }}</v-icon>
      {{ sf.name }}
    </v-chip>

    <DialogFilterRename :filter="renaming" @close="renaming = null" />
  </div>
</template>

<script setup lang="ts">
import {computed, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import {useRoute} from 'vue-router'
import {useItemsStore} from '@/stores/items'
import {useContextMenu} from '@/stores/contextMenu'
import {useDialogsStore} from '@/stores/dialogs'
import {useItemsFiltersController} from '@/composable/itemsFiltersController'
import {useItemsPageCommands} from '@/composable/itemsPageCommands'
import {typedApi} from '@/services/typedApi'
import {getSavedFilters} from '@/services/filterService'
import DialogFilterRename from '@/components/dialogs/filters/DialogFilterRename.vue'
import {
  hasSavedViewLayout,
  pickSavedViewLayout,
} from '@/utils/savedViewLayout'
import {finishSavedQuickRestore, restoreSavedQuickFilter} from '@/utils/savedQuickFilters'
import type { SavedFilter, ContextMenuEntry } from '@/types/stores'

defineProps<{label?: string}>()

const route = useRoute()
const {t} = useI18n()
const itemsStore = useItemsStore()
const contextMenuStore = useContextMenu()
const dialogsStore = useDialogsStore()
const filtersController = useItemsFiltersController()
const pageCommands = useItemsPageCommands()

const savedFilters = computed(() => itemsStore.filters_saved || [])

const renaming = ref<SavedFilter | null>(null)

const activate = async (savedFilter: SavedFilter) => {
  const layout = pickSavedViewLayout(savedFilter as Record<string, unknown>)
  itemsStore.quick = restoreSavedQuickFilter(savedFilter.quickFilters, itemsStore.type)
  try {
    if (hasSavedViewLayout(layout)) {
      await pageCommands.applySavedViewLayout(layout)
    }

    let filters = savedFilter.filters
    if (filters && Array.isArray(filters)) {
      filters = filters.map((filter) => ({...filter, id: null}))
    }

    itemsStore.updateState({key: 'page', value: 1})
    await Promise.resolve(filtersController.applySaved(filters || []))
  } finally {
    finishSavedQuickRestore()
  }
}

const deleteSavedFilter = async (savedFilter: SavedFilter) => {
  if (!savedFilter?.id) return
  await typedApi.deleteSavedFilter(Number(savedFilter.id))
  await getSavedFilters()
}

const confirmDelete = (savedFilter: SavedFilter) => {
  dialogsStore.confirm.variant = 'delete'
  dialogsStore.confirm.text = t('filters.delete_saved_filter_confirm')
  dialogsStore.confirm.checkBox = false
  dialogsStore.confirm.checkBoxText = ''
  dialogsStore.confirm.checkBox2 = false
  dialogsStore.confirm.checkBox2Text = ''
  dialogsStore.confirm.checkBox2RequiresPrimary = false
  dialogsStore.confirm.action = () => {
    void deleteSavedFilter(savedFilter)
  }
  dialogsStore.confirm.show = true
}

const showContextMenu = (event: MouseEvent, savedFilter: SavedFilter) => {
  event.preventDefault()

  const content: ContextMenuEntry[] = [
    {
      name: t('common.apply'),
      type: 'item',
      icon: 'check',
      action: () => {
        void activate(savedFilter)
      },
    },
    {
      name: t('common.edit'),
      type: 'item',
      icon: 'pencil',
      action: () => { renaming.value = savedFilter },
    },
    {type: 'divider'},
    {
      name: t('common.delete'),
      type: 'item',
      icon: 'delete',
      color: 'red',
      action: () => confirmDelete(savedFilter),
    },
  ]

  contextMenuStore.showContextMenu({
    content,
    x: event.clientX,
    y: event.clientY,
  })
}
</script>

<style lang="scss" scoped>
.sf-chips__label {
  margin-inline: 4px 4px;
  font-size: 0.875rem;
  font-weight: 400;
  color: rgba(var(--v-theme-on-surface), 0.6);
}

.sf-chips {
  margin-bottom: 16px;

  .v-chip {
    cursor: pointer;
    transition: all 0.2s ease;

    &:hover {
      transform: translateY(-1px);
      box-shadow: 0 2px 4px rgba(0, 0, 0, 0.1);
    }
  }
}
</style>
