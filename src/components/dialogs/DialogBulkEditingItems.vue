<template>
  <EditDialogShell
    v-if="dialog"
    :show="dialog"
    :header="t('bulk_editing.title')"
    :subheader="t('bulk_editing.selected_count', { count: itemsStore.selection.length })"
    icon="pencil-plus"
    :buttons="hasEditableFields ? buttons : []"
    :dirty="activeChangesCount > 0"
    :loading="saving"
    v-model:unsaved-confirm="unsavedConfirm"
    @visibility-change="onVisibilityChange"
    @request-close="requestClose"
    @discard="close"
  >
    <div class="editing editing--sections bulk-editing">
      <template v-if="hasEditableFields">
        <div class="bulk-editing-toolbar">
          <span class="bulk-editing-hint">
            {{ activeChangesCount
              ? t('bulk_editing.changes_count', { count: activeChangesCount })
              : t('bulk_editing.mode_hint') }}
          </span>
          <v-chip
            v-for="field in changedFields"
            :key="field.key"
            :color="getMode(field.key)?.color"
            :prepend-icon="getMode(field.key)?.icon"
            :title="`${getMode(field.key)?.label}: ${field.name}`"
            variant="tonal"
            size="small"
            @click="scrollToField(field.key)"
          >
            {{ field.name }}
          </v-chip>
          <v-spacer/>
          <v-btn
            v-if="activeChangesCount && !saving"
            size="small"
            variant="text"
            prepend-icon="mdi-restore"
            @click="resetAll"
          >
            {{ t('bulk_editing.reset_all') }}
          </v-btn>
        </div>

        <div v-if="loadedItems.length < itemsStore.selection.length" class="bulk-editing-partial">
          <v-icon size="16" icon="mdi-information-outline" />
          {{ t('bulk_editing.preview_partial', {
            loaded: loadedItems.length,
            total: itemsStore.selection.length,
          }) }}
        </div>

        <div ref="grid" class="editing-grid">
          <EditingSectionHeader
            v-if="presetFields.length && pinnedFields.length"
            class="field--full"
            :title="t('bulk_editing.preset_section')"
            icon="mdi-star-outline"
          />
          <BulkEditFieldCard
            v-for="field in presetFields"
            :key="field.key"
            :data-bulk-field="field.key"
            :field="field"
            :preview-items="loadedItems"
            :selected-total="itemsStore.selection.length"
            :edit-type="getEditType(field.key)"
            :all-modes="editModes"
            :value="values[field.key]"
            :show-icons="showIcons"
            :disabled="isFieldInputDisabled(field.key)"
            @set-mode="setEditMode(field, $event)"
            @update:value="setVal($event, field.key)"
          />

          <EditingSectionHeader
            v-if="pinnedFields.length"
            class="field--full"
            :title="presetFields.length ? t('bulk_editing.pinned_section') : t('bulk_editing.title')"
            icon="mdi-pin-outline"
          />
          <BulkEditFieldCard
            v-for="field in pinnedFields"
            :key="field.key"
            :data-bulk-field="field.key"
            :field="field"
            :preview-items="loadedItems"
            :selected-total="itemsStore.selection.length"
            :edit-type="getEditType(field.key)"
            :all-modes="editModes"
            :value="values[field.key]"
            :show-icons="showIcons"
            :disabled="isFieldInputDisabled(field.key)"
            @set-mode="setEditMode(field, $event)"
            @update:value="setVal($event, field.key)"
            @pick-date="pickDate(field.key)"
            @clear-date="clearDate(field.key)"
          />
        </div>
      </template>

      <v-alert
        v-else
        type="warning"
        class="text-caption"
        variant="tonal"
        density="compact"
        rounded="xl"
      >
        <div class="mb-2">
          {{ t('bulk_editing.no_meta_assigned', { type: itemsStore.type }) }}
          <br>
          {{ t('bulk_editing.assign_in_settings') }}
        </div>
        <div class="d-flex flex-wrap align-center ga-2">
          <v-btn
            color="primary"
            size="small"
            variant="flat"
            rounded="xl"
            :to="{ path: '/settings', query: { tab: 'library', view: 'media' } }"
            @click="dialogsStore.bulkEditingItems = false"
          >
            <v-icon start size="small">mdi-pin</v-icon>
            {{ t('bulk_editing.open_field_pinning') }}
          </v-btn>
          <button-documentation id="meta.assign"/>
        </div>
      </v-alert>
    </div>

    <template #dialogs>
      <v-dialog v-model="datePicker.dialog" width="290">
        <v-date-picker
          @update:model-value="setDate"
          :model-value="datePicker.value"
          :title="t('filters.select_date')"
          :header="t('filters.enter_date')"
          color="primary"
          rounded="xl"
        />
      </v-dialog>
    </template>
  </EditDialogShell>
</template>

<script setup lang="ts">
import {ref, computed, watch, defineAsyncComponent} from 'vue'
import {useI18n} from 'vue-i18n'
import EditDialogShell from '@/components/dialogs/editing/EditDialogShell.vue'
import EditingSectionHeader from '@/components/items/EditingSectionHeader.vue'
import {useEditDialogButtons} from '@/composable/useEditDialog'
import {useBulkMetaEdit} from '@/composable/useBulkMetaEdit'
import {useItemsStore} from '@/stores/items'
import {useDialogsStore} from '@/stores/dialogs'
import ButtonDocumentation from '@/components/ui/ButtonDocumentation.vue'
import type {MediaItem} from '@shared/entities/media'

const BulkEditFieldCard = defineAsyncComponent(() =>
  import('@/components/dialogs/BulkEditFieldCard.vue')
)

const itemsStore = useItemsStore()
const dialogsStore = useDialogsStore()
const {t} = useI18n()

const dialog = ref(true)
const unsavedConfirm = ref(false)

const close = () => {
  unsavedConfirm.value = false
  dialog.value = false
  dialogsStore.bulkEditingItems = false
}

const {
  presetFields,
  pinnedFields,
  hasEditableFields,
  showIcons,
  editModes,
  values,
  saving,
  datePicker,
  changedFields,
  activeChangesCount,
  getEditType,
  isFieldInputDisabled,
  setEditMode,
  setVal,
  pickDate,
  clearDate,
  setDate,
  resetAll,
  save,
} = useBulkMetaEdit({onApplied: close})

// The selection can span pages that were never loaded; their current values are unknown here.
const loadedItems = computed(() => itemsStore.selection
  .map((id) => itemsStore.getItemById(id))
  .filter((item): item is MediaItem => !!item))

const getMode = (key: string | number) =>
  editModes.value.find((mode) => mode.type === getEditType(key))

const grid = ref<HTMLElement | null>(null)
const scrollToField = (key: string | number) => {
  grid.value?.querySelector(`[data-bulk-field="${key}"]`)?.scrollIntoView({block: 'center'})
}

const {build: buildButtons} = useEditDialogButtons()

const buttons = computed(() => buildButtons({onSave: save}).map((button) => ({
  ...button,
  disabled: saving.value || activeChangesCount.value === 0,
})))

const requestClose = () => {
  if (activeChangesCount.value > 0 && !saving.value) {
    unsavedConfirm.value = true
    return
  }
  close()
}

const onVisibilityChange = (show: boolean) => {
  if (!show) requestClose()
}

watch(() => dialogsStore.bulkEditingItems, (newValue) => {
  if (!newValue && dialog.value) {
    close()
  }
})
</script>

<style scoped>
.bulk-editing-toolbar {
  position: sticky;
  top: 0;
  z-index: 2;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-block: 0 8px;
  padding-block: 8px;
  padding-inline: 12px;
  background: rgb(var(--v-theme-surface));
  box-shadow: 0 1px 0 rgba(var(--v-theme-on-surface), 0.08);
}

.bulk-editing-hint {
  font-size: 0.8125rem;
  color: rgba(var(--v-theme-on-surface), 0.6);
}

.bulk-editing-partial {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 12px 8px;
  font-size: 0.8125rem;
  color: rgba(var(--v-theme-on-surface), 0.7);
}
</style>
