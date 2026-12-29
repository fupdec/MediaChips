<template>
  <div class="inspector-bulk" @keydown="onKeydown">
    <InspectorSelectionPreview />

    <div class="inspector-bulk__summary">
      <span class="inspector-bulk__count">
        {{ t('originals.selected_count', {count: itemsStore.selection.length}) }}
      </span>
      <v-btn
        v-if="activeChangesCount"
        size="x-small"
        variant="text"
        prepend-icon="mdi-restore"
        :disabled="saving"
        @click="resetAll"
      >
        {{ t('bulk_editing.reset_all') }}
      </v-btn>
    </div>

    <!-- Same classes as the single-item editor, so rows share its inspector density. -->
    <div
      v-if="hasEditableFields"
      class="inspector-bulk__scroll editing editing--sections editing--inspector"
      :inert="saving"
    >
      <div class="editing-grid">
        <BulkEditFieldCard
          v-for="field in editableFields"
          :key="field.key"
          compact
          :field="field"
          :data-bulk-field="field.key"
          :preview-items="field.key === 'rating' && getEditType(field.key) ? loadedItems : undefined"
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
    </div>

    <div v-else class="inspector-bulk__scroll inspector-bulk__no-fields">
      <span>{{ t('bulk_editing.no_meta_assigned', {type: itemsStore.type}) }}</span>
      <v-btn
        color="primary"
        size="small"
        variant="tonal"
        prepend-icon="mdi-pin"
        :to="{path: '/settings', query: {tab: 'library', view: 'media'}}"
      >
        {{ t('bulk_editing.open_field_pinning') }}
      </v-btn>
    </div>

    <div v-if="hasEditableFields" class="inspector-bulk__actions">
      <v-btn
        class="inspector-bulk__action inspector-bulk__apply"
        color="primary"
        variant="flat"
        size="small"
        prepend-icon="mdi-content-save"
        :loading="saving"
        :disabled="!canSave || saving"
        @click="save"
      >
        {{ t('common.apply') }} ({{ itemsStore.selection.length }})
      </v-btn>
      <!-- The dialog starts with an empty draft, so don't drop pending changes silently. -->
      <v-btn
        class="inspector-bulk__action"
        color="primary"
        variant="tonal"
        size="small"
        prepend-icon="mdi-pencil-plus-outline"
        :disabled="activeChangesCount > 0 || saving"
        @click="emit('open-full')"
      >
        {{ t('browser_layout.open_full_editor') }}
      </v-btn>
    </div>

    <v-dialog v-model="datePicker.dialog" width="290">
      <v-date-picker
        :model-value="datePicker.value"
        :title="t('filters.select_date')"
        :header="t('filters.enter_date')"
        color="primary"
        rounded="xl"
        @update:model-value="setDate"
      />
    </v-dialog>
  </div>
</template>

<script setup lang="ts">
import {computed} from 'vue'
import type {MediaItem} from '@shared/entities/media'
import {useI18n} from 'vue-i18n'
import BulkEditFieldCard from '@/components/dialogs/BulkEditFieldCard.vue'
import InspectorSelectionPreview from '@/components/app/InspectorSelectionPreview.vue'
import {useBulkMetaEdit} from '@/composable/useBulkMetaEdit'
import {useItemsStore} from '@/stores/items'

const emit = defineEmits<{'open-full': []}>()

const itemsStore = useItemsStore()
const {t} = useI18n()
const loadedItems = computed(() => itemsStore.selection
  .map(id => itemsStore.getItemById(id))
  .filter((item): item is MediaItem => !!item))

const {
  editableFields,
  hasEditableFields,
  showIcons,
  editModes,
  values,
  saving,
  datePicker,
  activeChangesCount,
  canSave,
  getEditType,
  isFieldInputDisabled,
  setEditMode,
  setVal,
  pickDate,
  clearDate,
  setDate,
  resetAll,
  save,
} = useBulkMetaEdit({keepSelection: true})

defineExpose({
  hasUnsavedEdits: () => activeChangesCount.value > 0,
  discard: resetAll,
  isSaving: () => saving.value,
})

/** Space on a focused button must press it, not toggle the card under the selection cursor. */
function onKeydown(event: KeyboardEvent) {
  if (event.code !== 'Space') return
  if (event.target instanceof Element && event.target.closest('button')) event.stopPropagation()
}
</script>

<style scoped lang="scss">
.inspector-bulk {
  display: flex;
  flex-direction: column;
  flex: 1 1 auto;
  min-height: 0;
}

.inspector-bulk__summary {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
  min-height: 32px;
  padding: 2px 8px 4px 12px;
}

.inspector-bulk__count {
  flex: 1 1 auto;
  min-width: 0;
  font-size: 0.8125rem;
  font-weight: 600;
}

.inspector-bulk__scroll {
  flex: 1 1 auto;
  min-height: 0;
  overflow: auto;
  padding: 4px 8px 12px;
}

.inspector-bulk__no-fields {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 12px;
  padding-inline: 16px;
  font-size: 0.8125rem;
  color: rgba(var(--v-theme-on-surface), 0.7);
}

.inspector-bulk__actions {
  position: relative;
  z-index: 2;
  display: flex;
  gap: 8px;
  flex-shrink: 0;
  padding: 10px 12px 12px;
  background: rgb(var(--v-theme-surface));
  border-top: 1px solid rgba(var(--v-theme-on-surface), 0.06);
  box-shadow: 0 -8px 16px rgba(0, 0, 0, 0.12);
}

.inspector-bulk__action {
  flex: 1 1 0;
  min-width: 0;
}

/* Neutral disabled state, as on the single-item Save button. */
.inspector-bulk__apply.v-btn--disabled {
  opacity: 1;
  background: rgba(var(--v-theme-on-surface), 0.08) !important;
  color: rgba(var(--v-theme-on-surface), 0.4) !important;
}
</style>
