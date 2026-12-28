<template>
  <v-dialog v-model="dialog" width="960" scrollable :persistent="busy">
    <v-card rounded="xl" class="detach-dialog">
      <DialogHeader :header="t(allExceptPrimary ? 'media.detach_copies.all_title' : 'media.detach_copies.title')" icon="link-variant-off" :buttons="headerButtons" :closable="!busy" @close="dialog = false" />
      <v-card-text class="detach-dialog__body">
        <div class="detach-hint">
          <v-icon icon="mdi-information-outline" size="20" class="detach-hint__icon" />
          <div>
            {{ t(allExceptPrimary ? 'media.detach_copies.all_hint' : 'media.detach_copies.hint') }}
            <div v-if="mediaIds" class="mt-1 font-weight-medium">{{ t('media.detach_copies.scope_selection', {count: mediaIds.length}) }}</div>
          </div>
        </div>
        <v-text-field v-if="!allExceptPrimary" v-model="prefix" :label="t('media.detach_copies.prefix')" :hint="t('media.detach_copies.prefix_hint')" persistent-hint
          :disabled="busy" variant="outlined" density="comfortable" rounded="lg" class="detach-prefix" prepend-inner-icon="mdi-folder-outline"
          @keyup.enter="preview">
          <template #append-inner>
            <v-btn icon="mdi-folder-search-outline" variant="text" size="small" :disabled="busy" :title="t('common.select')" @click="browse = true" />
          </template>
        </v-text-field>
        <v-checkbox v-model="onlyUnavailable" :label="t('media.detach_copies.only_unavailable')" :disabled="busy" hide-details density="compact"
          color="primary" class="mt-1" />
        <v-alert v-if="error" type="error" variant="tonal" rounded="lg" density="compact" class="mt-3">{{ error }}</v-alert>
        <template v-if="result">
          <div v-if="!result.totalCopies" class="detach-empty">
            <v-icon icon="mdi-check-circle-outline" size="20" />
            {{ t(allExceptPrimary ? 'media.detach_copies.all_nothing' : 'media.detach_copies.nothing') }}
          </div>
          <div v-else class="detach-summary">
            <div class="detach-summary__main">
              <v-icon icon="mdi-link-variant-off" size="20" color="error" />
              <span>{{ t('media.detach_copies.summary', {cards: result.totalCards, copies: result.totalCopies}) }}</span>
            </div>
            <div v-if="result.skippedAllMatch" class="detach-summary__note">
              <v-icon icon="mdi-shield-check-outline" size="16" />
              {{ t('media.detach_copies.skipped', {count: result.skippedAllMatch}) }}
            </div>
            <div v-if="result.totalCards > result.cards.length" class="detach-summary__note">
              <v-icon icon="mdi-format-list-bulleted" size="16" />
              {{ t('media.detach_copies.shown', {shown: result.cards.length, total: result.totalCards}) }}
            </div>
          </div>
          <div v-if="result.cards.length" class="detach-results">
            <div v-for="card in result.cards" :key="card.mediaId" class="detach-card">
              <div class="detach-card__title" :title="card.title || `#${card.mediaId}`">{{ card.title || `#${card.mediaId}` }}</div>
              <div v-for="copy in card.detach" :key="copy.copyId" class="detach-path detach-path--remove" :title="formatDisplayPath(copy.path)">
                <v-icon icon="mdi-minus" size="14" class="detach-path__sign" />
                <span class="detach-path__text">{{ formatDisplayPath(copy.path) }}</span>
              </div>
              <div v-for="copy in card.keep" :key="copy.path" class="detach-path detach-path--keep" :title="formatDisplayPath(copy.path)">
                <v-icon icon="mdi-check" size="14" class="detach-path__sign" />
                <span class="detach-path__text">{{ formatDisplayPath(copy.path) }}</span>
              </div>
            </div>
          </div>
        </template>
      </v-card-text>
    </v-card>
    <DialogBrowseFolder v-model="browse" :initial-path="prefix" @confirm="onBrowse" />
  </v-dialog>
</template>

<script setup lang="ts">
import {formatDisplayPath} from '@/utils/displayPath'
import {computed, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {typedApi} from '@/services/typedApi'
import {setNotification} from '@/services/notificationService'
import {normalizePastedFilePath} from '@/utils/filePathInput'
import type {DetachCopiesPreview} from '@shared/mediaCopiesBulk'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import DialogBrowseFolder from './DialogBrowseFolder.vue'

const props = defineProps<{
  modelValue: boolean
  /** Prefilled prefix, e.g. `gdrive://` when opened from a delete confirmation. */
  initialPrefix?: string
  /** Limits detachment to these cards; omitted = the whole library. */
  mediaIds?: number[] | null
  /** Ignore the prefix: detach every copy except each card's primary one (needs `mediaIds`). */
  allExceptPrimary?: boolean
}>()
const emit = defineEmits<{'update:modelValue': [value: boolean]; applied: []}>()
const {t} = useI18n()
const dialog = computed({get: () => props.modelValue, set: (value) => emit('update:modelValue', value)})
const prefix = ref(props.initialPrefix || '')
const onlyUnavailable = ref(false)
const busy = ref(false)
const saving = ref(false)
const browse = ref(false)
const error = ref('')
const result = ref<DetachCopiesPreview | null>(null)

const query = () => props.allExceptPrimary
  ? {allExceptPrimary: true, onlyUnavailable: onlyUnavailable.value, mediaIds: props.mediaIds || []}
  : {prefix: prefix.value.trim(), onlyUnavailable: onlyUnavailable.value, ...(props.mediaIds ? {mediaIds: props.mediaIds} : {})}
const canPreview = computed(() => !busy.value && (props.allExceptPrimary ? Boolean(props.mediaIds?.length) : Boolean(prefix.value.trim())))
const headerButtons = computed(() => [
  // Destructive action sits left of Check, away from the close button.
  {text: t('media.detach_copies.apply', {count: result.value?.totalCopies || 0}), icon: 'link-variant-off', color: 'error',
    kind: result.value?.totalCopies ? 'tonal' as const : 'quiet' as const,
    disabled: busy.value || !result.value?.totalCopies, loading: saving.value, action: apply, order: 0},
  {text: t('media.detach_copies.check'), icon: 'magnify', color: 'primary', kind: 'primary' as const, disabled: !canPreview.value,
    loading: busy.value && !saving.value, action: preview, order: 1},
])
const onBrowse = (paths: string[]) => { if (paths[0]) prefix.value = String(normalizePastedFilePath(paths[0]) || '') }
function reset() { result.value = null; error.value = '' }
watch([prefix, onlyUnavailable], () => {
  reset()
  // Nothing to type in this mode, so the checkbox is the only input: refresh the plan right away.
  if (props.allExceptPrimary) void preview()
})
watch(dialog, (open) => { if (open) { prefix.value = props.initialPrefix || ''; onlyUnavailable.value = false; reset() } })
// Mounted already open (from a delete confirmation or the card menu): show the plan right away.
if (dialog.value && (prefix.value || props.allExceptPrimary)) void preview()

async function preview() {
  if (!canPreview.value) return
  busy.value = true
  reset()
  try {
    result.value = (await typedApi.previewDetachCopies(query())).data
  } catch {
    error.value = t('media.detach_copies.failed')
  } finally {
    busy.value = false
  }
}
async function apply() {
  if (busy.value || !result.value?.totalCopies) return
  busy.value = true
  saving.value = true
  error.value = ''
  try {
    const done = (await typedApi.applyDetachCopies({...query(), expectedCopies: result.value.totalCopies})).data
    emit('applied')
    setNotification({type: done.failed.length ? 'warning' : 'success',
      text: t(done.failed.length ? 'media.detach_copies.done_partial' : 'media.detach_copies.done', {copies: done.copies, cards: done.cards, failed: done.failed.length})})
    dialog.value = false
  } catch (err) {
    const code = (err as {response?: {data?: {code?: string}}})?.response?.data?.code
    error.value = t(code === 'plan_changed' ? 'media.detach_copies.plan_changed' : 'media.detach_copies.failed')
  } finally {
    busy.value = false
    saving.value = false
  }
}
</script>

<style scoped>
.detach-dialog { overflow: hidden; }
.detach-dialog__body { padding: 20px 24px 24px !important; }

.detach-hint {
  display: flex;
  gap: 12px;
  align-items: flex-start;
  margin-bottom: 20px;
  padding: 12px 16px;
  border-radius: 12px;
  font-size: 0.875rem;
  line-height: 1.5;
  background: rgba(var(--v-theme-info), 0.08);
  color: rgba(var(--v-theme-on-surface), 0.8);
}
.detach-hint__icon { flex-shrink: 0; margin-top: 1px; color: rgb(var(--v-theme-info)); }

.detach-empty {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 16px;
  padding: 12px 16px;
  border-radius: 12px;
  font-size: 0.875rem;
  background: rgba(var(--v-theme-success), 0.08);
  color: rgb(var(--v-theme-success));
}

.detach-summary {
  margin-top: 16px;
  padding: 12px 16px;
  border-radius: 12px;
  border: 1px solid rgba(var(--v-theme-error), 0.25);
  background: rgba(var(--v-theme-error), 0.05);
}
.detach-summary__main {
  display: flex;
  align-items: center;
  gap: 10px;
  font-size: 0.9375rem;
  font-weight: 600;
}
.detach-summary__note {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 6px;
  padding-left: 2px;
  font-size: 0.8125rem;
  color: rgba(var(--v-theme-on-surface), var(--v-medium-emphasis-opacity));
}

.detach-results {
  display: flex;
  flex-direction: column;
  gap: 8px;
  max-height: 380px;
  margin-top: 12px;
  padding-right: 4px;
  overflow-y: auto;
}
.detach-card {
  padding: 10px 14px;
  border-radius: 10px;
  border: 1px solid rgba(var(--v-border-color), var(--v-border-opacity));
  background: rgb(var(--v-theme-surface));
}
.detach-card__title {
  margin-bottom: 6px;
  font-size: 0.875rem;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.detach-path {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  margin-top: 2px;
  padding: 3px 8px;
  border-radius: 6px;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 0.75rem;
  line-height: 1.5;
}
.detach-path__sign { flex-shrink: 0; margin-top: 2px; }
.detach-path__text { min-width: 0; word-break: break-all; }
.detach-path--remove {
  color: rgb(var(--v-theme-error));
  background: rgba(var(--v-theme-error), 0.07);
}
.detach-path--remove .detach-path__text { text-decoration: line-through; text-decoration-color: rgba(var(--v-theme-error), 0.45); }
.detach-path--keep {
  color: rgb(var(--v-theme-success));
  background: rgba(var(--v-theme-success), 0.07);
}
</style>
