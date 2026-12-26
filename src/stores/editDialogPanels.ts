import {defineStore} from 'pinia'
import {computed, ref} from 'vue'
import {useSettingsStore} from '@/stores/settings'

/**
 * Expanded state of the edit dialog accordions, shared by every opening of the dialog.
 * Deliberately kept in memory only: it lasts until the app is closed.
 */
export const useEditDialogPanelsStore = defineStore('editDialogPanels', () => {
  const settings = useSettingsStore()
  const copies = ref(false)
  const markers = ref(true)

  // The Appearance setting is the starting state; changing it there replaces the session choice.
  const overviewChoice = ref<{expanded: boolean; setting: string}>()
  const overview = computed({
    get: () => {
      const setting = settings.editingOverviewExpanded
      return overviewChoice.value?.setting === setting ? overviewChoice.value.expanded : setting === '1'
    },
    set: (expanded: boolean) => {
      overviewChoice.value = {expanded, setting: settings.editingOverviewExpanded}
    },
  })

  return {overview, copies, markers}
})
