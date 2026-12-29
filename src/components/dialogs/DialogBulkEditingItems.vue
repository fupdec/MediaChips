<template>
  <EditDialogShell
    v-if="dialog"
    :show="dialog"
    :header="t('bulk_editing.title')"
    :subheader="t('bulk_editing.selected_count', { count: itemsStore.selection.length })"
    icon="pencil-plus"
    :buttons="hasEditableFields ? buttons : []"
    :dirty="isDirty"
    :loading="saving || applyingFiles"
    v-model:unsaved-confirm="unsavedConfirm"
    @visibility-change="onVisibilityChange"
    @request-close="requestClose"
    @discard="close"
  >
    <div class="editing editing--sections bulk-editing">
      <template v-if="hasEditableFields">
        <!-- Each tab is applied on its own, so a draft in one keeps the other closed. -->
        <div class="bulk-editing-toolbar">
          <v-tabs v-if="isMedia" v-model="tab" color="primary" density="compact" :aria-label="t('bulk_editing.title')">
            <v-tab value="fields" prepend-icon="mdi-form-select" :disabled="tab !== 'fields' && isDirty">{{ t('bulk_editing.tab_fields') }}</v-tab>
            <v-tab value="files" prepend-icon="mdi-file-edit-outline" :disabled="tab !== 'files' && isDirty">{{ t('bulk_editing.tab_files') }}</v-tab>
          </v-tabs>
          <template v-if="tab === 'fields'">
            <v-text-field
              v-model="search" class="bulk-search" :placeholder="t('bulk_editing.search_fields')"
              :aria-label="t('bulk_editing.search_fields')" prepend-inner-icon="mdi-magnify"
              clearable hide-details density="compact" variant="outlined"
            />
            <v-btn class="bulk-changed" variant="text" :color="changedOnly ? 'primary' : undefined" :aria-pressed="changedOnly"
              :prepend-icon="changedOnly ? 'mdi-check' : 'mdi-filter-outline'" @click="changedOnly = !changedOnly">
              {{ t('bulk_editing.changed_only') }}
            </v-btn>
          </template>
          <v-spacer v-if="isMedia"/>
          <BulkEditPresetMenu v-if="isMedia" :can-save="isDirty" :capture="capture" @pick="usePreset"/>
          <div v-if="isDirty || activeChangesCount" class="bulk-editing-status">
            <span v-if="isMedia && isDirty" class="bulk-editing-hint">{{ t('bulk_editing.tab_locked') }}</span>
            <template v-if="tab === 'fields' && activeChangesCount">
              <span class="bulk-editing-hint">
                {{ t('bulk_editing.changes_count', { count: activeChangesCount }) }}
              </span>
              <v-spacer/>
              <v-btn v-if="!saving" size="small" variant="text" prepend-icon="mdi-restore" @click="resetFields">
                {{ t('bulk_editing.reset_all') }}
              </v-btn>
            </template>
          </div>
        </div>

        <div v-if="tab === 'files'" class="bulk-editing-block">
          <span class="bulk-editing-hint">{{ t('bulk_editing.files_hint') }}</span>
          <LibraryActionStepRow
            v-if="fileDraft" :draft="fileDraft" :fields="pinnedFields"
            @update:draft="fileDraft = $event as FileDraft" @remove="fileDraft = null"
          />
          <div v-else class="bulk-editing-chips">
            <v-chip prepend-icon="mdi-form-textbox" @click="fileDraft = {kind: 'rename', mode: 'template', template: '{name}', find: '', replace: ''}">
              {{ t('library_actions.rename') }}
            </v-chip>
            <v-chip prepend-icon="mdi-folder-move-outline" @click="fileDraft = {kind: 'move', folder: '', subfolders: ''}">
              {{ t('library_actions.move') }}
            </v-chip>
          </div>
        </div>

        <template v-else>
        <div v-if="loadedItems.length < itemsStore.selection.length" class="bulk-editing-partial">
          <v-icon size="16" icon="mdi-information-outline" />
          {{ t('bulk_editing.preview_partial', {
            loaded: loadedItems.length,
            total: itemsStore.selection.length,
          }) }}
        </div>

        <div v-if="isMedia && tagFields.length" class="bulk-editing-block">
          <EditingSectionHeader :title="t('bulk_editing.tag_sources')" icon="mdi-tag-text-outline"/>
          <LibraryActionStepRow
            v-for="(draft, index) in tagSources" :key="draft.source" :draft="draft" :fields="tagFields"
            @update:draft="tagSources[index] = $event as TagSourceDraft" @remove="tagSources.splice(index, 1)"
          />
          <div v-if="unusedSources.length" class="bulk-editing-chips">
            <v-chip
              v-for="source in unusedSources" :key="source"
              :prepend-icon="source === 'name' ? 'mdi-tag-text-outline' : 'mdi-folder-pound-outline'"
              @click="tagSources.push({kind: 'tags_from', source, metaId: null})"
            >
              {{ t(`library_actions.tags_from_${source}`) }}
            </v-chip>
          </div>
        </div>

        <div class="editing-grid">
          <div v-if="!groups.length" class="pa-4 text-medium-emphasis">
            {{ t('common.no_results') }}
          </div>
          <template v-for="group in groups" :key="group.title">
            <EditingSectionHeader class="field--full" :title="group.title" :icon="group.icon"/>
            <BulkEditFieldCard
              v-for="field in group.fields"
              :key="field.key"
              :data-bulk-field="field.key"
              :field="field"
              :expanded="expanded.has(field.key)"
              @toggle="toggleField(field.key)"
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
          </template>
        </div>
        </template>

        <BulkEditPreviewList v-if="isMedia && activeSteps.length" :preview="preview" :checking="checking" :error="previewError"/>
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
import LibraryActionStepRow from '@/components/dialogs/LibraryActionStepRow.vue'
import BulkEditPresetMenu from '@/components/dialogs/BulkEditPresetMenu.vue'
import BulkEditPreviewList from '@/components/dialogs/BulkEditPreviewList.vue'
import {useBulkEditPreview} from '@/composable/useBulkEditPreview'
import {setNotification} from '@/services/notificationService'
import {trackOriginalJob} from '@/services/originalJobTracker'
import {libraryActionsApi} from '@/services/typedApi/libraryActions'
import {originalOperationsApi} from '@/services/typedApi/originalOperations'
import {getErrorResponseData} from '@/types/vue'
import {capturePreset, fitPreset, type BulkEditPreset} from '@/utils/bulkEditPresets'
import {fileDraftToStep, type FileDraft, type TagSourceDraft} from '@/utils/bulkEditSteps'
import {chunkIds} from '@/utils/trashBatches'
import {ORIGINAL_BATCH_MAX_ITEMS} from '@shared/originalOperations'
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
  editableFields,
  hasEditableFields,
  showIcons,
  editModes,
  values,
  edits,
  tagSources,
  steps,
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
} = useBulkMetaEdit({onApplied: close})

const isMedia = computed(() => itemsStore.type === 'media')
const tab = ref<'fields' | 'files'>('fields')
const fileDraft = ref<FileDraft | null>(null)
const applyingFiles = ref(false)
const tagFields = computed(() => pinnedFields.value.filter((field) => field.type === 'array'))
const unusedSources = computed(() => (['name', 'folder'] as const)
  .filter((source) => !tagSources.value.some((draft) => draft.source === source)))
const isDirty = computed(() => tab.value === 'files' ? fileDraft.value !== null : activeChangesCount.value > 0)

const activeSteps = computed(() => {
  if (!isMedia.value) return []
  if (tab.value === 'fields') return canSave.value ? steps.value : []
  const step = fileDraft.value && fileDraftToStep(fileDraft.value)
  return step ? [step] : []
})
const {preview, checking, error: previewError, refresh} = useBulkEditPreview(activeSteps, () => itemsStore.selection)

const capture = () => capturePreset(editableFields.value,
  {edits: edits.value, values: values.value, tagSources: tagSources.value}, tab.value === 'files' ? fileDraft.value : null)

function usePreset(preset: BulkEditPreset) {
  const {content, partial} = fitPreset(preset, editableFields.value)
  resetFields()
  fileDraft.value = content.file
  tab.value = content.file ? 'files' : 'fields'
  tagSources.value = content.tagSources
  for (const entry of content.fields) {
    const field = editableFields.value.find((item) => item.key === entry.key)
    if (!field) continue
    setEditMode(field, entry.editType)
    setVal(entry.value as Parameters<typeof setVal>[0], entry.key)
  }
  if (partial) setNotification({type: 'warning', title: preset.name, text: t('bulk_editing.preset_partial')})
}

/** Runs exactly the prepared operations shown in the preview. */
async function applyFiles() {
  const id = preview.value?.id
  if (!id || applyingFiles.value) return
  applyingFiles.value = true
  try {
    const result = await libraryActionsApi.apply(id)
    if (result.kind !== 'files') return
    for (const batch of chunkIds(result.operations, ORIGINAL_BATCH_MAX_ITEMS)) {
      trackOriginalJob((await originalOperationsApi.create(batch, {continueOnError: true})).data)
    }
    setNotification({type: 'info', title: t('library_actions.queued')})
    itemsStore.selection = []
    itemsStore.selected_last = null
    itemsStore.isSelect = false
    close()
  } catch (cause) {
    setNotification({
      type: 'error', title: t('bulk_editing.save_error'),
      text: getErrorResponseData<{message?: string}>(cause)?.message || (cause instanceof Error ? cause.message : String(cause)),
    })
    refresh()
  } finally {
    applyingFiles.value = false
  }
}

// The selection can span pages that were never loaded; their current values are unknown here.
const loadedItems = computed(() => itemsStore.selection
  .map((id) => itemsStore.getItemById(id))
  .filter((item): item is MediaItem => !!item))

const search = ref('')
const changedOnly = ref(false)
const expanded = ref(new Set<string | number>())
type Field = typeof editableFields.value[number]

function toggleField(key: Field['key']) {
  if (!expanded.value.delete(key)) expanded.value.add(key)
}

function resetFields() {
  resetAll()
  expanded.value.clear()
  search.value = ''
  changedOnly.value = false
}

const groups = computed(() => {
  const query = search.value?.trim().toLocaleLowerCase() || ''
  const matches = (field: Field) => (!changedOnly.value || getEditType(field.key)) &&
    field.name.toLocaleLowerCase().includes(query)
  return [
    {title: t('bulk_editing.preset_section'), icon: 'mdi-star-outline', fields: presetFields.value.filter(matches)},
    {title: t('bulk_editing.pinned_section'), icon: 'mdi-pin-outline', fields: pinnedFields.value.filter(matches)},
  ].filter(group => group.fields.length)
})

const {build: buildButtons} = useEditDialogButtons()

const buttons = computed(() => buildButtons({onSave: tab.value === 'files' ? applyFiles : save}).map((button) => ({
  ...button,
  ...(tab.value === 'files' && {text: t('common.apply'), icon: 'check'}),
  disabled: saving.value || applyingFiles.value || Boolean(previewError.value)
    || (tab.value === 'files' ? !preview.value?.id : !canSave.value),
})))

const requestClose = () => {
  // Started file operations go on without the dialog; closing it halfway would hide a failure.
  if (applyingFiles.value) return
  if (isDirty.value && !saving.value) {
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
.bulk-editing {
  --bulk-inset: 12px;
}

/* One inset for the hint, section titles, chips and field rows. */
.bulk-editing.bulk-editing :deep(.editing-group-header) {
  min-height: 28px;
  padding: 20px var(--bulk-inset) 12px;
  gap: 8px;
}

.bulk-editing.bulk-editing :deep(.editing-group-header:first-child) {
  padding-top: 10px;
}

.bulk-editing.bulk-editing :deep(.editing-group-header__line) {
  background: rgba(var(--v-theme-on-surface), 0.12);
}

.bulk-editing :deep(.v-tabs.v-slide-group) {
  border: 1px solid rgba(var(--v-theme-on-surface), 0.14);
  overflow: hidden;
}

.bulk-editing-toolbar > .v-tabs {
  margin-block: 0;
}

.bulk-search {
  flex: 1 1 180px;
  max-width: 360px;
}

.bulk-search :deep(.v-field),
.bulk-changed.v-btn {
  border-radius: 12px;
  background: rgba(var(--v-theme-on-surface), 0.035);
  box-shadow: inset 0 0 0 1px rgba(var(--v-theme-on-surface), 0.1);
  transition: background-color 150ms, box-shadow 150ms;
}

.bulk-search :deep(.v-field:hover),
.bulk-changed.v-btn:hover {
  box-shadow: inset 0 0 0 1px rgba(var(--v-theme-primary), 0.35);
}

.bulk-search :deep(.v-field--focused) {
  background: rgb(var(--v-theme-surface));
  box-shadow: inset 0 0 0 2px rgb(var(--v-theme-primary));
}

/* The toolbar draws its own border and focus ring. */
.bulk-search :deep(.v-field__outline) {
  display: none;
}

.bulk-search :deep(input::placeholder) {
  opacity: 0.65;
}

.bulk-changed.v-btn {
  height: var(--edit-deck-control-h, 40px);
  padding-inline: 16px;
}

.bulk-changed.v-btn[aria-pressed="true"] {
  background: rgba(var(--v-theme-primary), 0.12);
  box-shadow: inset 0 0 0 1px rgba(var(--v-theme-primary), 0.32);
}

.bulk-editing-toolbar {
  position: sticky;
  /* The dialog body scrolls and keeps padding above the content. Stick into
     that padding so the hint sits flush under the header, with no gap. */
  top: calc(-1 * var(--edit-deck-pad-y, 10px));
  z-index: 2;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin: 0 calc(-1 * var(--edit-deck-pad-x, 14px)) 4px;
  padding: 8px calc(var(--edit-deck-pad-x, 14px) + var(--bulk-inset)) 10px;
  background: rgb(var(--v-theme-surface));
}

.bulk-editing-status,
.bulk-editing-chips {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}

.bulk-editing-status {
  flex-basis: 100%;
}

.bulk-editing-block {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 4px var(--bulk-inset) 8px;
}

/* The block already carries the shared inset, so the title lines up with the chips. */
.bulk-editing.bulk-editing .bulk-editing-block :deep(.editing-group-header) {
  padding: 4px 0 8px;
}

.bulk-editing-hint {
  font-size: 0.8125rem;
  color: rgba(var(--v-theme-on-surface), 0.6);
}

.bulk-editing-partial {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 var(--bulk-inset) 8px;
  font-size: 0.8125rem;
  color: rgba(var(--v-theme-on-surface), 0.7);
}

.bulk-editing :deep(.editing-grid) {
  padding-bottom: 4px;
}
</style>
