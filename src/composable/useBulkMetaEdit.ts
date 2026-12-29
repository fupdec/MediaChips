import {computed, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import dayjs from 'dayjs'
import {typedApi} from '@/services/typedApi'
import {useItemsStore} from '@/stores/items'
import {useSettingsStore} from '@/stores/settings'
import {useItemsListSync} from '@/composable/itemsListSync'
import {reloadTagsCatalog} from '@/composable/appCatalogs'
import {shouldReloadListAfterBulkAction} from '@/utils/resolveSelection'
import {sortPinnedAssignmentItems} from '@/utils/pinnedMetaOrder'
import {
  applyBulkTagChanges,
  applyBulkValueChanges,
  buildBulkPresetPatch,
} from '@/utils/cardOptimisticPatch'
import {setNotification} from '@/services/notificationService'
import {getErrorResponseData} from '@/types/vue'
import {libraryActionsApi} from '@/services/typedApi/libraryActions'
import {BULK_SHIFT, isInvalidBulkRatingReplace} from '@/utils/bulkEditPreview'
import {buildBulkEditSteps, type TagSourceDraft} from '@/utils/bulkEditSteps'
import type {Meta} from '@/types/stores'
import type {MediaItem} from '@shared/entities/media'

export interface BulkEditFieldMeta extends Meta {
  ratingMax?: number
  ratingIcon?: string
  ratingIconEmpty?: string
  ratingIconHalf?: string
  ratingHalf?: boolean
  ratingColor?: string
  hint?: string
}

export interface BulkEditField {
  key: string | number
  kind: string
  type: string
  name: string
  icon?: string
  hint?: string
  meta?: BulkEditFieldMeta
}

export interface BulkEditMode {
  type: number
  icon: string
  color: string
  label: string
}

type FieldKey = string | number
type FieldValue = string | number | boolean | unknown[] | null

/** Draft and saving of a bulk metadata edit, shared by the full dialog and the inspector. */
export function useBulkMetaEdit(options: {
  /** Leave the cards selected after applying, so further edits can follow. */
  keepSelection?: boolean
  onApplied?: () => void
} = {}) {
  const itemsStore = useItemsStore()
  const settingsStore = useSettingsStore()
  const listSync = useItemsListSync()
  const {t} = useI18n()

  const values = ref<Record<FieldKey, FieldValue>>({})
  const edits = ref<Record<FieldKey, number>>({})
  /** Tags to be taken from file or folder names; media only. */
  const tagSources = ref<TagSourceDraft[]>([])
  const saving = ref(false)
  const datePicker = ref<{
    dialog: boolean
    metaId: FieldKey | null
    value: FieldValue
  }>({
    dialog: false,
    metaId: null,
    value: null,
  })

  const pinned = computed((): Meta[] => {
    const seen = new Set<number>()
    return sortPinnedAssignmentItems(itemsStore.safeAssigned)
      .map((item) => item.meta)
      .filter((meta): meta is Meta => {
        if (!meta?.id) return false
        if (seen.has(meta.id)) return false
        seen.add(meta.id)
        return true
      })
  })

  const presetFields = computed((): BulkEditField[] => {
    const fields: BulkEditField[] = []
    const itemType = itemsStore.type
    const tagMeta = itemsStore.meta || {}

    if (itemType === 'media') {
      fields.push({
        key: 'rating',
        kind: 'preset',
        type: 'preset-rating',
        name: t('meta.default_names.rating'),
        icon: 'star',
      })
      fields.push({
        key: 'favorite',
        kind: 'preset',
        type: 'preset-favorite',
        name: t('meta.default_names.favorite'),
        icon: 'heart',
      })
    } else if (itemType === 'tag') {
      if (tagMeta.rating) {
        fields.push({
          key: 'rating',
          kind: 'preset',
          type: 'preset-rating',
          name: t('meta.default_names.rating'),
          icon: 'star',
        })
      }
      if (tagMeta.favorite) {
        fields.push({
          key: 'favorite',
          kind: 'preset',
          type: 'preset-favorite',
          name: t('meta.default_names.favorite'),
          icon: 'heart',
        })
      }
    }

    if (settingsStore.count_number_of_views === '1') {
      fields.push({
        key: 'views',
        kind: 'preset',
        type: 'number',
        name: t('settings_labels.appearance.number_of_views'),
        icon: 'eye',
      })
    }

    return fields
  })

  const pinnedFields = computed((): BulkEditField[] =>
    pinned.value.map((meta) => ({
      key: meta.id,
      kind: 'meta',
      name: meta.name || '',
      icon: meta.icon,
      hint: String(meta.hint ?? ''),
      type: meta.type || '',
      meta: meta as BulkEditFieldMeta,
    }))
  )

  const editableFields = computed((): BulkEditField[] => [
    ...presetFields.value,
    ...pinnedFields.value,
  ])

  const hasEditableFields = computed(() => editableFields.value.length > 0)

  const showIcons = computed(() =>
    settingsStore.showIconsOfMetaInEditingDialog === '1'
  )

  const changedFields = computed(() =>
    editableFields.value.filter((field) => (edits.value[field.key] || 0) > 0)
  )

  const activeChangesCount = computed(() => changedFields.value.length + tagSources.value.length)

  const steps = computed(() =>
    buildBulkEditSteps(editableFields.value, {edits: edits.value, values: values.value, tagSources: tagSources.value}))

  /** The result differs from card to card, so the server has to work it out. */
  const dependsOnCards = computed(() => tagSources.value.length > 0
    || changedFields.value.some((field) => getEditType(field.key) === BULK_SHIFT))

  const hasInvalidRatingReplace = computed(() =>
    changedFields.value.some((field) =>
      isInvalidBulkRatingReplace(field, getEditType(field.key), values.value[field.key]),
    )
  )

  const canSave = computed(() => activeChangesCount.value > 0 && !hasInvalidRatingReplace.value)

  const editModes = computed((): BulkEditMode[] => [
    {
      type: 0,
      icon: 'mdi-equal',
      color: 'info',
      label: t('bulk_editing.mode_keep'),
    },
    {
      type: 1,
      icon: 'mdi-close-circle-outline',
      color: 'error',
      label: t('bulk_editing.mode_delete'),
    },
    {
      type: 2,
      icon: 'mdi-reload-alert',
      color: 'warning',
      label: t('bulk_editing.mode_replace'),
    },
    {
      type: 3,
      icon: 'mdi-plus-circle-outline',
      color: 'success',
      label: t('bulk_editing.mode_add_short'),
    },
    {
      type: 4,
      icon: 'mdi-minus-circle-outline',
      color: 'deep-orange',
      label: t('bulk_editing.mode_remove_short'),
    },
    ...(itemsStore.type === 'media' ? [{
      type: BULK_SHIFT,
      icon: 'mdi-plus-minus-variant',
      color: 'primary',
      label: t('bulk_editing.mode_shift'),
    }] : []),
  ])

  const getEditType = (fieldKey: FieldKey) => edits.value[fieldKey] || 0

  const isFieldInputDisabled = (fieldKey: FieldKey) => {
    const editType = getEditType(fieldKey)
    return editType === 0 || editType === 1
  }

  const initValues = (fields: BulkEditField[] = editableFields.value) => {
    for (const field of fields) {
      edits.value[field.key] = 0

      if (field.type === 'array') {
        values.value[field.key] = []
      } else if (field.type === 'boolean' || field.type === 'preset-favorite') {
        values.value[field.key] = 0
      } else if (
        field.type === 'number'
        || field.type === 'rating'
        || field.type === 'preset-rating'
      ) {
        values.value[field.key] = 0
      } else {
        values.value[field.key] = null
      }
    }
  }

  const save = async () => {
    const items_type = itemsStore.type
    const selected_items_ids = [...itemsStore.selection]

    if (!selected_items_ids.length || saving.value) return

    if (items_type !== 'media' && items_type !== 'tag') return

    // Guard the handler and hotkeys even if a button is still enabled.
    if (hasInvalidRatingReplace.value) return

    const changes = pinnedFields.value
      .map((field) => ({
        metaId: field.key,
        editType: edits.value[field.key] || 0,
        metaType: field.type,
        value: values.value[field.key],
      }))
      .filter((change) => change.editType > 0)

    const presetChanges = presetFields.value
      .map((field) => ({
        field: String(field.key),
        editType: edits.value[field.key] || 0,
        value: values.value[field.key],
      }))
      .filter((change) => change.editType > 0)

    const cardSteps = items_type === 'media' && dependsOnCards.value ? steps.value : null

    if (!changes.length && !presetChanges.length && !cardSteps) {
      options.onApplied?.()
      return
    }

    const notificationDetails = [
      ...selected_items_ids.slice(0, 2).map(id => itemsStore.getItemById(id)?.name || `#${id}`),
      editableFields.value.filter(field => (edits.value[field.key] || 0) > 0).map(field => field.name).join(', '),
    ]
    saving.value = true

    try {
      let updated = selected_items_ids.length
      if (cardSteps) {
        const prepared = await libraryActionsApi.preview({scope: {ids: selected_items_ids.map(Number)}, steps: cardSteps})
        if (prepared.id) await libraryActionsApi.apply(prepared.id)
        updated = prepared.total
      } else {
        await typedApi.applyBulkMeta({
          itemType: items_type,
          itemIds: selected_items_ids,
          changes,
          presetChanges,
        })
      }

      // The inspector is not modal: the user may have left for another list while saving,
      // and media and tag ids overlap, so patching that list would touch unrelated cards.
      const sameList = itemsStore.type === items_type

      const presetPatch = buildBulkPresetPatch(presetChanges)
      const bulkChanges = changes.map((change) => ({
        metaId: Number(change.metaId),
        editType: Number(change.editType),
        metaType: String(change.metaType || ''),
        value: change.value,
      }))
      // Results that depend on the card come with the reload below.
      for (const id of sameList && !cardSteps ? selected_items_ids : []) {
        const current = itemsStore.getItemById(id)
        if (!current) continue
        const patch: Partial<MediaItem> = {...presetPatch}
        if (bulkChanges.some((change) => change.metaType === 'array')) {
          patch.tags = applyBulkTagChanges(current.tags, bulkChanges)
        }
        if (bulkChanges.some((change) => change.metaType !== 'array')) {
          patch.values = applyBulkValueChanges(current.values, bulkChanges)
        }
        if (Object.keys(patch).length) {
          itemsStore.updateItem({id, item: patch})
        }
      }

      setNotification({
        context: notificationDetails,
        type: updated ? 'success' : 'info',
        title: updated ? t('bulk_editing.save_success', {count: updated}) : t('bulk_editing.nothing_changed'),
      })

      resetAll()
      options.onApplied?.()

      if (sameList) {
        const reloadList = shouldReloadListAfterBulkAction(selected_items_ids)
        listSync.getItemsFromDb(reloadList
          ? {type: items_type}
          : {ids: selected_items_ids, type: items_type})
      }

      const hasTagChanges = Boolean(cardSteps) || changes.some((change) => change.metaType === 'array')
      if (hasTagChanges) {
        void reloadTagsCatalog()
      }

      if (!options.keepSelection) {
        itemsStore.selection = []
        itemsStore.selected_last = null
        itemsStore.isSelect = false
      }
    } catch (error) {
      console.error('Error saving bulk edits:', error)

      setNotification({
        context: notificationDetails,
        type: 'error',
        title: t('bulk_editing.save_error'),
        text: getErrorResponseData<{ message?: string }>(error)?.message
          || (error instanceof Error ? error.message : String(error)),
      })
    } finally {
      saving.value = false
    }
  }

  const setEditMode = (field: BulkEditField, mode: number) => {
    // A difference and a rating share the value but do not mean the same.
    if (mode === BULK_SHIFT) values.value[field.key] = 0.5
    else if (getEditType(field.key) === BULK_SHIFT) values.value[field.key] = 0
    edits.value[field.key] = mode
  }

  const resetAll = () => {
    initValues()
    tagSources.value = []
  }

  const setVal = (val: FieldValue, fieldKey: FieldKey) => {
    values.value[fieldKey] = val
  }

  const pickDate = (fieldKey: FieldKey) => {
    if (isFieldInputDisabled(fieldKey)) return

    datePicker.value.dialog = true
    datePicker.value.value = values.value[fieldKey]
    datePicker.value.metaId = fieldKey
  }

  const clearDate = (fieldKey: FieldKey) => {
    if (isFieldInputDisabled(fieldKey)) return
    values.value[fieldKey] = null
  }

  const setDate = (date: unknown) => {
    datePicker.value.dialog = false
    if (datePicker.value.metaId !== null && date) {
      values.value[datePicker.value.metaId] = dayjs(date as string | Date).format('YYYY-MM-DD')
    }
  }

  initValues()

  // Pinned fields can arrive or change while the inspector is open; the current draft survives that.
  watch(editableFields, (fields) => {
    initValues(fields.filter((field) => !(field.key in edits.value)))
  })

  return {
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
    changedFields,
    activeChangesCount,
    hasInvalidRatingReplace,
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
  }
}
