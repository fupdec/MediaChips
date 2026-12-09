<template>
  <slot name="activator" :open="open">
    <v-btn class="history-trigger" prepend-icon="mdi-history" append-icon="mdi-chevron-right" variant="tonal" color="primary" rounded="lg" :disabled="disabled" @click="open">{{ t('change_history.title') }}</v-btn>
  </slot>
  <v-dialog v-model="visible" :aria-label="t('change_history.title')" class="change-history-dialog" max-width="1040" :persistent="busy" scrollable>
    <v-card class="operation-dialog history-dialog" rounded="lg">
      <DialogHeader :header="t('change_history.title')" icon="history" :closable="!busy" @close="visible = false" />
      <v-card-text class="operation-body">
        <div class="operation-hero">
          <div class="operation-hero__text">
            <p>{{ t('change_history.workspace_hint') }}</p>
          </div>
          <v-btn variant="outlined" prepend-icon="mdi-refresh" rounded="lg" size="small" :disabled="loading || detailsLoading || busy" @click="loadOperations(true)">{{ t('change_history.refresh') }}</v-btn>
        </div>
        <v-alert v-if="error" type="error" variant="tonal" rounded="lg" class="mb-2" role="alert">{{ error }}</v-alert>
        <v-alert v-if="success" type="success" variant="tonal" rounded="lg" class="mb-2" role="status">{{ success }}</v-alert>
        <v-progress-linear v-if="loading || detailsLoading" indeterminate color="primary" :aria-label="t('change_history.loading')" />
        <div v-if="!loading && !operations.length && !error" class="operation-empty history-empty">
          <div class="operation-empty__icon"><v-icon icon="mdi-history" size="36" /></div>
          <h3>{{ t('change_history.empty_title') }}</h3>
          <p>{{ t('change_history.empty') }}</p>
        </div>
        <div v-else-if="operations.length" class="history-layout">
          <aside class="history-sidebar">
            <div class="operation-section-heading"><h3><v-icon icon="mdi-history" size="16" aria-hidden="true" />{{ t('change_history.operations') }}</h3><v-chip color="primary" size="x-small" variant="tonal">{{ operations.length }}{{ moreOperations ? '+' : '' }}</v-chip></div>
            <v-list class="history-timeline" :aria-label="t('change_history.operations')">
              <v-list-item v-for="operation in operations" :key="operation.id" :active="selected?.id === operation.id" :disabled="busy || loading || detailsLoading"
                class="history-operation" rounded="lg" color="primary" @click="selectOperation(operation)">
                <div class="history-operation__top">
                  <v-icon :icon="operation.remaining === 0 ? 'mdi-check-circle-outline' : sourceIcon(operation.source)" :color="operation.remaining === 0 ? 'success' : undefined" size="16" />
                  <time :datetime="operation.occurredAt" :title="exactDate(operation.occurredAt)">{{ relativeDate(operation.occurredAt) }}</time>
                </div>
                <div v-if="operation.changedFields?.length" class="history-operation__chips history-chips" :title="operation.changedFields.map(fieldChipTitle).join(' · ')">
                  <span v-if="operation.source === 'history:restore'" class="history-operation__source">{{ sourceLabel(operation.source) }}</span>
                  <v-chip v-for="field in operation.changedFields.slice(0, 8)" :key="`${field.field}:${field.action || ''}`" :prepend-icon="fieldChipIcon(field)" :color="fieldChipColor(field)" :title="fieldChipTitle(field)" :aria-label="fieldChipTitle(field)" size="x-small" variant="tonal" class="history-chip">{{ fieldLabel(field) }}</v-chip>
                  <v-chip v-if="operation.changedFields.length > 8" size="x-small" variant="outlined">+{{ operation.changedFields.length - 8 }}</v-chip>
                </div>
                <div v-else class="history-operation__title">{{ sourceLabel(operation.source) }}</div>
                <div class="history-operation__summary">{{ t('change_history.summary', {items: operation.items, fields: operation.fields}) }}</div>
                <div v-if="operation.remaining === 0" class="history-operation__restored text-success">{{ t('change_history.restored') }}</div>
              </v-list-item>
            </v-list>
            <v-btn v-if="moreOperations" block variant="text" prepend-icon="mdi-chevron-down" :disabled="loading || detailsLoading || busy" @click="loadOperations(false)">{{ t('change_history.more') }}</v-btn>
          </aside>
          <section v-if="selected" class="history-detail" :aria-label="t('change_history.details')" :aria-busy="detailsLoading">
            <div class="history-detail__header">
              <div>
                <span class="operation-eyebrow">{{ t('change_history.details') }}</span>
                <h2 v-if="selected.changedFields?.length" class="history-chips history-detail__chips">
                  <v-chip v-if="selected.source === 'history:restore'" prepend-icon="mdi-backup-restore" size="small" variant="outlined" class="history-chip">{{ sourceLabel(selected.source) }}</v-chip>
                  <v-chip v-for="field in selected.changedFields" :key="`${field.field}:${field.action || ''}`" :prepend-icon="fieldChipIcon(field)" :color="fieldChipColor(field)" :title="fieldChipTitle(field)" :aria-label="fieldChipTitle(field)" size="small" variant="tonal" class="history-chip">{{ fieldLabel(field) }}</v-chip>
                </h2>
                <h2 v-else>{{ sourceLabel(selected.source) }}</h2>
                <time class="history-detail__date" :datetime="selected.occurredAt" :title="exactDate(selected.occurredAt)">{{ exactDate(selected.occurredAt) }}</time>
              </div>
              <v-btn v-if="selected.remaining" prepend-icon="mdi-undo" color="primary" variant="flat" rounded="lg" size="small" :disabled="!selected.remaining || busy || loading || detailsLoading" :loading="busy" @click="restore()">
                {{ t('change_history.undo_operation', {count: selected.remaining}) }}
              </v-btn>
              <v-chip v-if="!selected.remaining" color="success" variant="tonal" prepend-icon="mdi-check-circle-outline" size="x-small">{{ t('change_history.restored') }}</v-chip>
            </div>
            <div class="history-detail__summary">
              <div class="history-stat"><v-icon icon="mdi-card-multiple-outline" size="16" /><div><strong>{{ selected.items }}</strong><span>{{ t('change_history.items_label') }}</span></div></div>
              <div class="history-stat"><v-icon icon="mdi-text-box-edit-outline" size="16" /><div><strong>{{ selected.fields }}</strong><span>{{ t('change_history.fields_label') }}</span></div></div>
              <div class="history-stat"><v-icon icon="mdi-backup-restore" size="16" /><div><strong>{{ selected.remaining }}</strong><span>{{ t('change_history.remaining_label') }}</span></div></div>
            </div>
            <div class="history-undo">
              <span class="history-undo__hint">{{ t('change_history.undo_hint') }}</span>

            </div>
            <section v-for="group in fieldGroups" :key="group.key" class="history-entity">
              <header class="history-entity__header">
                <div class="history-field__entity-icon"><v-icon :icon="group.entityType === 'tag' ? 'mdi-tag-outline' : group.entityType === 'mark' ? 'mdi-bookmark-outline' : 'mdi-file-outline'" size="18" /></div>
                <div class="history-field__name">
                  <h3>{{ group.entityName || `${t(`change_history.entities.${group.entityType}`)} #${group.entityId}` }}</h3>
                  <span>{{ t(`change_history.entities.${group.entityType}`) }} #{{ group.entityId }}</span>
                </div>
              </header>
              <div v-for="field in group.fields" :key="field.id" class="history-field" :class="{'history-field--restored': !!field.restoredAt}">
                <div class="history-field__header">
                  <h4 v-if="historyTagAction(field)" class="history-field__label">{{ t(historyTagAction(field) === 'added' ? 'change_history.tag_added' : 'change_history.tag_removed') }}</h4>
                  <h4 v-else class="history-field__label"><v-chip :prepend-icon="fieldChipIcon(field)" size="small" color="primary" variant="tonal" class="history-chip">{{ fieldLabel(field) }}</v-chip></h4>
                  <v-btn size="x-small" variant="text" :color="field.restoredAt ? 'success' : 'primary'" :prepend-icon="field.restoredAt ? 'mdi-check' : 'mdi-backup-restore'" rounded="lg" :disabled="busy || loading || detailsLoading || !!field.restoredAt" @click="restore(field.id)">
                    {{ t(field.restoredAt ? 'change_history.restored' : 'change_history.restore_field') }}
                  </v-btn>
                </div>
                <div v-if="historyTagAction(field)" class="history-tag-change">
                  <v-chip :color="historyTagAction(field) === 'added' ? 'success' : 'error'" :prepend-icon="historyTagAction(field) === 'added' ? 'mdi-tag-plus-outline' : 'mdi-tag-minus-outline'" size="small" variant="tonal" class="history-chip">{{ fieldLabel(field) }}</v-chip>
                </div>
                <div v-else class="history-values">
                  <div class="history-value-panel history-value-panel--before"><span class="history-value-label"><v-icon icon="mdi-minus" size="14" />{{ t('change_history.before') }}</span><HistoryValue :value="field.before" :field="field.field" /></div>
                  <v-icon size="18" class="history-values__arrow" icon="mdi-arrow-right" />
                  <div class="history-value-panel history-value-panel--after"><span class="history-value-label"><v-icon icon="mdi-plus" size="14" />{{ t('change_history.after') }}</span><HistoryValue :value="field.after" :field="field.field" /></div>
                </div>
              </div>
            </section>
            <v-btn v-if="moreFields" block variant="text" prepend-icon="mdi-chevron-down" :disabled="busy || loading || detailsLoading" @click="loadFields(false)">{{ t('change_history.more') }}</v-btn>
          </section>
        </div>
      </v-card-text>
      <div class="operation-footer"><v-icon icon="mdi-shield-check-outline" size="17" /><span>{{ t('change_history.protection_hint') }}</span></div>
    </v-card>
  </v-dialog>
</template>
<script setup lang="ts">
import {computed, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import dayjs from 'dayjs'
import relativeTime from 'dayjs/plugin/relativeTime'
import 'dayjs/locale/de'
import 'dayjs/locale/fr'
import 'dayjs/locale/ja'
import 'dayjs/locale/ko'
import 'dayjs/locale/pl'
import 'dayjs/locale/tr'
import 'dayjs/locale/it'
import 'dayjs/locale/zh-tw'
import 'dayjs/locale/pt-br'
import 'dayjs/locale/es'
import 'dayjs/locale/zh-cn'
import 'dayjs/locale/ru'
import type {HistoryChangedField, HistoryEntity, HistoryField, HistoryOperation} from '@shared/changeHistory'
import HistoryValue from '@/components/dialogs/history/HistoryValue.vue'
import {historyTagAction} from '@/utils/historyTagAction'
import {groupHistoryFields} from '@/utils/groupHistoryFields'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import {typedApi} from '@/services/typedApi'
import {getErrorResponseData} from '@/types/vue'
import {useItemsListSync} from '@/composable/itemsListSync'
import {reloadTagsCatalog} from '@/composable/appCatalogs'
import {useEventBus} from '@/utils/eventBus'

const props = defineProps<{entityType?: HistoryEntity; entityId?: number; disabled?: boolean; modelValue?: boolean}>()
const emit = defineEmits<{restored: []; 'update:modelValue': [value: boolean]}>()
const {t, te, locale} = useI18n()
const listSync = useItemsListSync()
const eventBus = useEventBus()
const visible = ref(false), loading = ref(false), detailsLoading = ref(false), busy = ref(false)
const error = ref(''), success = ref('')
const operations = ref<HistoryOperation[]>([]), fields = ref<HistoryField[]>([])
const selected = ref<HistoryOperation | null>(null)
const moreOperations = ref(false), moreFields = ref(false)
const fieldGroups = computed(() => groupHistoryFields(fields.value))

dayjs.extend(relativeTime)
const dateLocale = computed(() => locale.value === 'cn' ? 'zh-cn' : locale.value === 'tw' ? 'zh-tw' : locale.value === 'pt' ? 'pt-br' : locale.value)
const now = ref(Date.now())

watch(visible, (open, _, onCleanup) => {
  if (!open) return
  now.value = Date.now()
  const timer = setInterval(() => { now.value = Date.now() }, 30_000)
  onCleanup(() => clearInterval(timer))
})

function relativeDate(text: string) { return dayjs(text).locale(dateLocale.value).from(now.value) }
function exactDate(text: string) { return new Date(text).toLocaleString(dateLocale.value, {year: 'numeric', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', second: '2-digit'}) }
function sourceLabel(source: string) {
  if (source === 'automatic:image-tags') return t('automatic_image_tags.title')
  if (source === 'history:restore') return t('change_history.restore_source')
  if (source.includes('bulk-meta') || source === 'bulk-edit') return t('change_history.bulk_source')
  return t(source === 'system' ? 'change_history.system_source' : 'change_history.edit_source')
}
function fieldChipIcon(field: HistoryChangedField) {
  if (field.action === 'added') return 'mdi-tag-plus-outline'
  if (field.action === 'removed') return 'mdi-tag-minus-outline'
  if (field.field.startsWith('tag:')) return 'mdi-tag-outline'
  if (field.field.startsWith('value:')) return 'mdi-tune-variant'
  const icons: Record<string, string> = {
    name: 'mdi-format-title', rating: 'mdi-star-outline', favorite: 'mdi-heart-outline',
    bookmark: 'mdi-bookmark-outline', views: 'mdi-eye-outline', mediaCreatedAt: 'mdi-calendar-outline',
    deletedAt: 'mdi-calendar-remove-outline', color: 'mdi-palette-outline', text: 'mdi-text',
    time: 'mdi-clock-start', end: 'mdi-clock-end', $record: 'mdi-bookmark-outline',
  }
  return icons[field.field] || 'mdi-pencil-outline'
}
function fieldChipColor(field: HistoryChangedField) {
  return field.action === 'added' ? 'success' : field.action === 'removed' ? 'error' : 'primary'
}
function fieldChipTitle(field: HistoryChangedField) {
  const label = fieldLabel(field)
  return field.action ? `${t(field.action === 'added' ? 'change_history.tag_added' : 'change_history.tag_removed')}: ${label}` : label
}
function sourceIcon(source: string) {
  if (source === 'automatic:image-tags') return 'mdi-tag-check-outline'
  return source === 'history:restore' ? 'mdi-backup-restore' : source === 'system' ? 'mdi-cog-outline' : source.includes('bulk') ? 'mdi-layers-outline' : 'mdi-pencil-outline'
}
function fieldLabel(field: Pick<HistoryField, 'field' | 'fieldLabel'>) {
  const key = `change_history.fields.${field.field === '$record' ? 'record' : field.field}`
  return te(key) ? t(key) : field.fieldLabel
}
function failure(cause: unknown) {
  const status = (cause as {response?: {status?: number}})?.response?.status
  error.value = status === 409 ? t('change_history.conflict')
    : getErrorResponseData<{message?: string}>(cause)?.message || t('change_history.error')
}
async function open() {
  if (props.disabled) return
  visible.value = true
  error.value = ''; success.value = ''; selected.value = null; fields.value = []
  await loadOperations(true)
}
watch(() => props.modelValue, (value) => {
  if (value) void open()
  else if (value === false) visible.value = false
}, {immediate: true})
watch(visible, (value) => emit('update:modelValue', value))

async function loadOperations(reset: boolean) {
  loading.value = true
  error.value = ''
  try {
    const result = await typedApi.getChangeHistory({entityType: props.entityType, entityId: props.entityId, offset: reset ? 0 : operations.value.length})
    operations.value = reset ? result.data.items : [...operations.value, ...result.data.items]
    moreOperations.value = result.data.hasMore
    if (reset) {
      selected.value = operations.value.find(op => op.id === selected.value?.id) || operations.value[0] || null
      fields.value = []
      if (selected.value) await loadFields(true)
    }
  } catch (cause) { failure(cause) }
  finally { loading.value = false }
}
async function selectOperation(operation: HistoryOperation) {
  selected.value = operation; fields.value = []; error.value = ''; success.value = ''
  await loadFields(true)
}
async function loadFields(reset: boolean) {
  if (!selected.value) return
  detailsLoading.value = true
  try {
    const result = await typedApi.getChangeHistoryDetails(selected.value.id, reset ? 0 : fields.value.length)
    fields.value = reset ? result.data.items : [...fields.value, ...result.data.items]
    moreFields.value = result.data.hasMore
  } catch (cause) { failure(cause) }
  finally { detailsLoading.value = false }
}
async function restore(fieldId?: number) {
  if (!selected.value || busy.value) return
  busy.value = true; error.value = ''; success.value = ''
  try {
    const result = await typedApi.restoreChangeHistory(selected.value.id, fieldId)
    success.value = t('change_history.success', {count: result.data.restored})
    listSync.getItemsFromDb({type: 'media'})
    listSync.getItemsFromDb({type: 'tag'})
    eventBus.emit('markers:reload')
    void reloadTagsCatalog()
    await loadOperations(true)
    emit('restored')
  } catch (cause) { failure(cause) }
  finally { busy.value = false }
}
</script>

<style scoped lang="scss" src="@/assets/styles/operation-dialog.scss"></style>

<style scoped lang="scss">
.history-trigger {
  min-height: 40px;
  padding-inline: 14px;
  border: 1px solid rgba(var(--v-theme-primary), .14);
  font-size: .8125rem;
  font-weight: 500;
  letter-spacing: 0;
  text-transform: none;
  :deep(.v-btn__prepend) { margin-inline-end: 10px; }
  :deep(.v-btn__append) { margin-inline-start: 16px; opacity: .6; }
}
.history-dialog {
  --operation-border: rgba(var(--v-theme-on-surface), .1);
  --operation-muted: rgba(var(--v-theme-on-surface), .6);
  background: rgb(var(--v-theme-surface));
  box-shadow: 0 24px 80px rgba(0, 0, 0, .24);

  :deep(.dialog-header) {
    box-shadow: none;
    border-bottom: 1px solid var(--operation-border);
  }
  @media (max-width: 600px) {
    :deep(.dialog-header .content) { min-height: 52px; padding: 8px 20px; }
    :deep(.dialog-header .headline__title) { font-size: 1rem; font-weight: 600; }
    :deep(.dialog-header__close) { width: 32px; height: 32px; }
  }
  .operation-body {
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
    padding: 0 !important;
  }
  .operation-body > :not(.history-layout, .history-empty) { flex-shrink: 0; }
  .operation-hero { padding: 20px; margin: 0; border: 0; border-bottom: 1px solid var(--operation-border); border-radius: 0; background: transparent; }
  .operation-hero p { font-size: .8125rem; }
  .v-btn { min-height: 32px; font-size: .75rem; }
  .history-layout { flex: 1 1 auto; min-height: 0; grid-template: minmax(0, 1fr) / 292px minmax(0, 1fr); gap: 0; }
  .history-sidebar {
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding-inline: 16px;
    border-inline-end: 1px solid var(--operation-border);
    background: rgba(var(--v-theme-on-surface), .025);
  }
  .history-sidebar > :not(.history-timeline) { flex-shrink: 0; }
  .operation-section-heading { margin: 12px 0; }
  .operation-section-heading h3 { display: flex; align-items: center; gap: 6px; font-size: .8125rem; font-weight: 600; }
  .operation-section-heading .v-icon { color: rgb(var(--v-theme-primary)); }
  .history-timeline { min-height: 0; max-height: none; padding-right: 4px; }
  .history-operation {
    padding: 12px !important;
    margin-bottom: 6px;
    border-color: var(--operation-border);
    border-radius: 8px !important;
    background: rgb(var(--v-theme-surface));
    &__top { font-size: .6875rem; gap: 6px; }
    &__title { font-size: .8125rem; margin: 6px 0 3px; }
    &__summary { font-size: .75rem; }
    &__chips { display: flex; flex-wrap: wrap; gap: 5px; margin: 8px 0 6px; }
    &__source { flex-basis: 100%; font-size: .6875rem; font-weight: 500; }
    &.v-list-item--active {
      border-color: rgba(var(--v-theme-primary), .35);
      border-inline-start: 3px solid rgb(var(--v-theme-primary));
      padding-inline-start: 10px !important;
    }
  }
  .history-detail { min-height: 0; overflow-y: auto; padding-inline: 24px 20px; border: 0; }
  .history-timeline, .history-detail { overscroll-behavior-y: contain; scrollbar-width: thin; }
  .history-detail__header { margin: 20px 0 14px; flex-wrap: wrap; align-items: center; }
  .operation-eyebrow { font-size: .6875rem; margin-bottom: 4px; }
  .history-chips { display: flex; flex-wrap: wrap; gap: 6px; }
  .history-chip { max-width: 100%; height: auto; min-height: 20px; padding-block: 3px; }
  .history-chip :deep(.v-chip__content) { min-width: 0; white-space: normal; overflow-wrap: anywhere; line-height: 1.4; }
  .history-detail h2.history-detail__chips { display: flex; margin-bottom: 8px; }
  .history-detail h2 { display: block; font-size: 1.125rem; font-weight: 600; margin: 0 0 4px; }
  .history-detail__date { font-size: .75rem; }
  .history-detail__summary { gap: 10px 18px; margin-bottom: 8px; }
  .history-stat { border: 0; border-radius: 0; padding: 0; background: transparent; gap: 6px; }
  .history-stat > .v-icon { color: rgb(var(--v-theme-primary)); }
  .history-stat strong { font-weight: 600; }
  .history-undo {
    margin-bottom: 22px;
    padding: 0 0 18px;
    border: 0;
    border-bottom: 1px solid var(--operation-border);
    border-radius: 0;
    background: transparent;
  }
  .history-undo__hint { font-size: .75rem; line-height: 1.6; }
  .history-entity { margin-bottom: 16px; overflow: hidden; border: 1px solid var(--operation-border); border-radius: 10px; }
  .history-entity__header { display: flex; align-items: center; gap: 10px; margin: 0; padding: 12px 14px; background: rgba(var(--v-theme-on-surface), .025); }
  .history-entity__header h3 { margin: 0 0 2px; font-size: .875rem; font-weight: 600; overflow-wrap: anywhere; }
  .history-field__label { flex: 1; min-width: 100px; margin: 0; font-size: .8125rem; font-weight: 600; overflow-wrap: anywhere; }
  .history-field { margin: 0; border: 0; border-top: 1px solid var(--operation-border); border-radius: 0; background: rgb(var(--v-theme-surface)); }
  .history-field__header { padding: 8px 14px 0; gap: 8px; background: transparent; }
  .history-field__entity-icon { align-items: center; justify-content: center; width: 28px; height: 28px; border-radius: 6px; background: rgba(var(--v-theme-on-surface), .045); }
  .history-field h3 { display: block; margin: 0 0 3px; font-size: .8125rem; font-weight: 600; }
  .history-field__name > span { font-size: .6875rem; }
  .history-tag-change { padding: 6px 14px 14px; }
  .history-field--restored .history-tag-change { opacity: .65; }
  .history-values { padding: 6px 14px 14px; gap: 12px; grid-template-columns: minmax(0, 1fr) 18px minmax(0, 1fr); border: 0; }
  .history-value-panel { min-width: 0; padding: 10px 12px; border-radius: 6px; border: 0; background: rgba(var(--v-theme-on-surface), .025); }
  .history-value-panel--after { background: rgba(var(--v-theme-primary), .065); }
  .history-value-label { font-size: .625rem; margin-bottom: 4px; }
  .history-value { font-size: .8125rem; line-height: 1.6; }
  .operation-footer { padding: 12px 20px; background: transparent; font-size: .6875rem; }
  .history-empty { min-height: 0; height: 260px; }
}
@media (max-width: 700px) {
  .history-dialog {
    .operation-hero { padding: 14px; }
    :deep(.dialog-header .content) { padding-inline: 14px; }
    .history-layout { grid-template: none; grid-template-columns: minmax(0, 1fr); grid-auto-rows: minmax(0, auto); }
    .history-sidebar { padding-inline: 14px; border-inline-end: 0; }
    .history-timeline { max-height: 180px; }
    .history-detail { padding: 0 14px; border-top: 1px solid var(--operation-border); }
    .history-field__header > .v-btn { margin-left: auto; }
    .history-values { grid-template-columns: minmax(0, 1fr); }
    .history-values__arrow { justify-self: center; transform: rotate(90deg); }
    .operation-footer { padding: 12px 14px; }
  }
}
</style>
