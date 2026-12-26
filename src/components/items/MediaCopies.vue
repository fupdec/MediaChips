<template>
  <v-expansion-panels class="media-copies" :class="initiallyExpanded ? 'media-copies--standalone' : 'edit-deck-panel'" variant="accordion" :model-value="expandedPanel" @update:model-value="onExpandedPanel">
    <v-expansion-panel elevation="0" @group:selected="onExpanded">
      <v-expansion-panel-title v-if="!initiallyExpanded" class="media-copies__header" hide-actions v-slot="{expanded}">
        <v-icon size="16" class="media-copies__chevron" aria-hidden="true">{{ expanded ? 'mdi-chevron-up' : 'mdi-chevron-down' }}</v-icon>
        <v-icon size="15" class="media-copies__section-icon" aria-hidden="true">mdi-file-multiple-outline</v-icon>
        <span class="media-copies__heading">{{ t('copies.title') }}</span>
        <span v-if="data" class="media-copies__count" aria-hidden="true">{{ data.copies.length }}</span>
      </v-expansion-panel-title>
      <v-expansion-panel-text>
        <div class="media-copies__body">
          <v-progress-linear v-if="loading" indeterminate color="primary" rounded :aria-label="t('copies.title')" />
          <template v-if="data">
            <ul class="media-copies__list">
              <li v-for="copy in data.copies" :key="copy.id" class="media-copies__copy" :class="{'media-copies__copy--preferred': copy.id === data.preferredId}">
                <span class="media-copies__provider-icon" aria-hidden="true"><v-icon size="20">{{ providerIcon(copy.provider) }}</v-icon></span>
                <div class="media-copies__copy-content">
                  <div class="media-copies__copy-heading">
                    <span class="media-copies__provider">{{ providerLabel(copy.provider) }}</span>
                    <span v-if="copy.size" class="media-copies__size">{{ getReadableFileSize(copy.size) }}</span>
                    <span class="media-copies__availability" :class="availabilityColor(copy.availability) && `text-${availabilityColor(copy.availability)}`">
                      <span class="media-copies__status-dot" aria-hidden="true" />
                      {{ t('sources.catalog.states.' + copy.availability) }}
                    </span>
                    <v-icon v-if="copy.verified && copy.relationship !== 'version'" class="media-copies__verified" size="15" color="success"
                      role="img" v-tooltip:top="verificationLabel(copy)" :aria-label="verificationLabel(copy)">mdi-check-decagram-outline</v-icon>
                    <span v-else-if="copy.relationship === 'version' || data.copies.length > 1" class="media-copies__verification">
                      <v-icon size="14" :color="copy.relationship === 'version' ? 'info' : undefined" aria-hidden="true">{{ copy.relationship === 'version' ? 'mdi-file-compare' : 'mdi-shield-outline' }}</v-icon>
                      {{ verificationLabel(copy) }}
                    </span>
                    <span v-if="copy.id === data.preferredId" class="media-copies__badge">{{ t('copies.preferred') }}</span>
                  </div>
                  <CompactPath class="media-copies__path" :path="copyDisplayPath(copy.path)" />
                </div>
                <div class="media-copies__actions">
                  <v-btn v-if="copy.id === data.preferredId || (copy.verified && data.copies.length > 1)" class="media-copies__action" :class="{'media-copies__action--active': copy.id === data.preferredId}"
                    :icon="copy.id === data.preferredId ? 'mdi-star' : 'mdi-star-outline'" variant="text" size="small" :aria-pressed="copy.id === data.preferredId"
                    v-tooltip:top="t(copy.id === data.preferredId ? 'copies.unprefer' : 'copies.prefer')" :aria-label="t('copies.prefer') + ': ' + copyDisplayPath(copy.path)"
                    :disabled="pending || loading" @click="prefer(copy.id === data.preferredId ? null : copy.id)" />
                  <v-btn class="media-copies__action" :class="{'media-copies__action--active': copiedId === copy.id}"
                    :icon="copiedId === copy.id ? 'mdi-check' : 'mdi-content-copy'" variant="text" size="small"
                    v-tooltip:top="t('common.copy_path')" :aria-label="t('common.copy_path') + ': ' + copyDisplayPath(copy.path)"
                    @click="copyPath(copy)" />
                  <v-btn class="media-copies__action" icon="mdi-download-outline" variant="text" size="small" v-tooltip:top="t('copies.download')" :aria-label="t('copies.download') + ': ' + copyDisplayPath(copy.path)" :loading="downloading === copy.id" :disabled="!!downloading" @click="download(copy.id)" />
                  <v-btn class="media-copies__action" icon="mdi-file-cog-outline" variant="text" size="small" v-tooltip:top="t('copies.operate')" :aria-label="t('copies.operate') + ': ' + copyDisplayPath(copy.path)" @click="emit('operate', copy.id)" />
                  <v-menu location="bottom end" :offset="4" min-width="180" :transition="false">
                    <template #activator="{props: menuProps}">
                      <v-btn v-bind="menuProps" class="media-copies__action" icon="mdi-dots-vertical" variant="text" size="small" v-tooltip:top="t('common.more')" :aria-label="t('common.more') + ': ' + copyDisplayPath(copy.path)" />
                    </template>
                    <!-- Same markup as ContextMenu.vue, so both menus look alike. -->
                    <v-list density="compact" class="context-menu" :lines="false" nav rounded="lg">
                      <div class="wrapper">
                        <template v-for="entry in copyMenu(copy)" :key="entry.icon">
                          <div v-if="entry.divided" class="context-menu__divider" role="separator" />
                          <v-list-item class="pr-3" link :disabled="entry.disabled" @click="entry.action">
                            <v-list-item-title>
                              <v-icon class="mr-3" :color="entry.color">{{ entry.icon }}</v-icon>
                              {{ entry.name }}
                            </v-list-item-title>
                          </v-list-item>
                        </template>
                      </div>
                    </v-list>
                  </v-menu>
                </div>
              </li>
            </ul>
            <p v-if="data.preferredId === null && data.copies.length > 1" class="media-copies__automatic">{{ t('copies.preferred') }}: {{ t('copies.automatic') }}</p>
            <slot name="source" />
            <v-expansion-panels class="media-copies__section edit-deck-panel" variant="accordion" v-model="addLocalPanel">
              <v-expansion-panel elevation="0">
                <v-expansion-panel-title class="media-copies__header" hide-actions v-slot="{expanded}">
                  <v-icon size="16" class="media-copies__chevron" aria-hidden="true">{{ expanded ? 'mdi-chevron-up' : 'mdi-chevron-down' }}</v-icon>
                  <v-icon size="15" class="media-copies__section-icon" aria-hidden="true">mdi-file-plus-outline</v-icon>
                  <span class="media-copies__heading">{{ t('copies.add_local') }}</span>
                </v-expansion-panel-title>
                <v-expansion-panel-text>
                  <form class="media-copies__add" @submit.prevent="attach">
                    <div class="media-copies__add-fields">
                      <v-text-field v-model="localPath" :aria-label="t('copies.local_path')" :placeholder="t('copies.local_path')" variant="outlined" rounded="lg" density="compact" hide-details single-line :disabled="pending || loading">
                        <template v-if="fileExtensions.length" #append-inner>
                          <v-btn icon="mdi-folder-search-outline" variant="text" size="x-small" :disabled="pending || loading" v-tooltip:top="t('common.select')" :aria-label="t('common.select')" @click.stop="browseOpen = true" />
                        </template>
                      </v-text-field>
                      <v-btn type="submit" class="media-copies__attach" color="primary" variant="tonal" size="small" :loading="checking" :disabled="!localPath.trim() || pending || loading">{{ t('copies.attach') }}</v-btn>
                    </div>
                    <p v-if="checking" class="media-copies__checking" role="status">{{ t(settings.copyVerificationSha256 === '1' ? 'copies.checking_full' : 'copies.checking') }}</p>
                  </form>
                </v-expansion-panel-text>
              </v-expansion-panel>
            </v-expansion-panels>
            <DialogBrowseFolder v-model="browseOpen" :file-extensions="fileExtensions" :initial-path="parentFolder(localPath.trim())"
              :header="t('copies.add_local')" :z-index="2700" persistent @confirm="([path]) => { localPath = path }" />
            <div class="media-copies__search-row">
              <v-expansion-panels class="media-copies__section edit-deck-panel" variant="accordion" :model-value="discoveryPanel" @update:model-value="onDiscoveryPanel">
                <v-expansion-panel elevation="0">
                  <v-expansion-panel-title class="media-copies__header" hide-actions v-slot="{expanded}">
                    <v-icon size="16" class="media-copies__chevron" aria-hidden="true">{{ expanded ? 'mdi-chevron-up' : 'mdi-chevron-down' }}</v-icon>
                    <v-icon size="15" class="media-copies__section-icon" aria-hidden="true">mdi-folder-search-outline</v-icon>
                    <span class="media-copies__heading">{{ t('copyDiscovery.title') }}</span>
                  </v-expansion-panel-title>
                  <v-expansion-panel-text>
                    <MediaCopyDiscovery
                      class="media-copies__discovery"
                      :media-id="mediaId"
                      :show-heading="false"
                      compact
                      collapse-history
                      @changed="load"
                      @active="onDiscoveryActive"
                    />
                  </v-expansion-panel-text>
                </v-expansion-panel>
              </v-expansion-panels>
              <div class="media-copies__help">
                <v-tooltip location="top" max-width="440" open-on-focus>
                  <template #activator="{props: tooltipProps}">
                    <v-btn v-bind="tooltipProps" icon="mdi-information-outline" variant="text"
                      size="x-small" :aria-label="t('copies.help')" />
                  </template>
                  <strong>{{ t('copies.help') }}</strong>
                  <p class="mt-2">{{ t('copies.hint') }}</p>
                  <p class="mt-2">{{ t('copies.merge_hint') }}</p>
                </v-tooltip>
              </div>
            </div>
          </template>
          <slot v-else-if="!loading" name="source" />
          <v-alert v-if="error" type="error" variant="tonal" density="compact" class="media-copies__error" role="alert">{{ error }}</v-alert>
        </div>
      </v-expansion-panel-text>
    </v-expansion-panel>
  </v-expansion-panels>
</template>
<script setup lang="ts">
import {computed, onBeforeUnmount, ref, watch} from 'vue'
import MediaCopyDiscovery from './MediaCopyDiscovery.vue'
import DialogBrowseFolder from '@/components/dialogs/DialogBrowseFolder.vue'
import CompactPath from '@/components/elements/CompactPath.vue'
import {getReadableFileSize} from '@/services/formatUtils'
import {useI18n} from 'vue-i18n'
import {combineMediaTypeExtensions, parseMediaTypeExtensions} from '@/utils/mediaType'
import {parentFolder} from '@/utils/folderPath'
import {useSettingsStore} from '@/stores/settings'
import {useAppStore} from '@/stores/app'
import {useEditDialogPanelsStore} from '@/stores/editDialogPanels'
import {mediaCopiesApi as api, downloadMediaCopy} from '@/services/typedApi/mediaCopies'
import {COPY_PROVIDER_ICONS, copyDisplayPath} from '@/services/originalCopyChoice'
import {useItemsListSync} from '@/composable/itemsListSync'
import type {MediaCopy, MediaCopies} from '@shared/mediaCopies'
import type {OriginalOperation} from '@shared/originalOperations'
const props = defineProps<{mediaId: number; initiallyExpanded?: boolean}>()
const emit = defineEmits<{operate: [copyId: string, kind?: OriginalOperation['kind']]}>()
const panels = useEditDialogPanelsStore()
const expandedPanel = ref<number | undefined>(props.initiallyExpanded || panels.copies ? 0 : undefined)
// Only a user's toggle is remembered, not the forced opening while a search job runs.
function onExpandedPanel(value: unknown) {
  expandedPanel.value = value === 0 ? 0 : undefined
  if (!props.initiallyExpanded) panels.copies = value === 0
}
const {t, te} = useI18n()
const providerIcon = (provider: MediaCopy['provider']) => COPY_PROVIDER_ICONS[provider]
const providerLabel = (provider: MediaCopy['provider']) => provider === 'nas' ? 'NAS' : t(`sources.catalog.kinds.${provider}`)
const availabilityColor = (availability: MediaCopy['availability']) => availability === 'available' ? 'success' : availability === 'unavailable' ? 'warning' : undefined
const verificationLabel = (copy: MediaCopy) => t(copy.relationship === 'version' ? 'duplicateSimilarity.version'
  : !copy.verified ? 'copies.unverified' : copy.verificationMethod ? `copies.verified_${copy.verificationMethod}` : 'copies.verified')
const app = useAppStore()
const settings = useSettingsStore()
const sync = useItemsListSync()
const data = ref<MediaCopies>()
const loading = ref(false)
const pending = ref(false)
const checking = ref(false)
const localPath = ref('')
const browseOpen = ref(false)
const fileExtensions = computed(() => parseMediaTypeExtensions(combineMediaTypeExtensions(app.mediaTypes)))
const error = ref('')
const discoveryForcedOpen = ref(false)
const discoveryUserOpen = ref(false)
const discoveryOpen = computed(() => discoveryForcedOpen.value || discoveryUserOpen.value)
const addLocalPanel = ref<number | undefined>()
const discoveryPanel = computed(() => discoveryOpen.value ? 0 : undefined)
let generation = 0
function onDiscoveryActive(active: boolean) {
  discoveryForcedOpen.value = active
  // Keep the copies panel and discovery block visible while a job runs.
  if (active) expandedPanel.value = 0
}
function onDiscoveryPanel(value: unknown) {
  if (discoveryForcedOpen.value) return
  discoveryUserOpen.value = value === 0
}
const showError = (err: unknown) => {
  const code = (err as {response?: {data?: {code?: string}}})?.response?.data?.code || 'failed'
  error.value = t(te(`copies.errors.${code}`) ? `copies.errors.${code}` : 'copies.errors.failed')
}
async function load() {
  const current = generation
  loading.value = true; error.value = ''
  try { const response = await api.list(props.mediaId); if (current === generation) data.value = response.data }
  catch (err) { if (current === generation) showError(err) }
  finally { if (current === generation) loading.value = false }
}
function onExpanded(value: {value: boolean}) { if (value.value) void load() }
defineExpose({refresh: load})
async function action(run: () => ReturnType<typeof api.list>, refresh = false) {
  if (pending.value) return
  const current = generation
  pending.value = true; error.value = ''
  try {
    const response = await run()
    if (current !== generation) return
    data.value = response.data
    if (refresh) { localPath.value = ''; sync.getItemsFromDb({ids: [props.mediaId], type: 'media'}) }
  } catch (err) { if (current === generation) showError(err) }
  finally { if (current === generation) pending.value = false }
}
const prefer = (id: string | null) => action(() => api.prefer(props.mediaId, id))
const detach = (id: string) => action(() => api.detach(props.mediaId, id), true)
interface CopyMenuEntry {name: string; icon: string; color?: string; disabled?: boolean; divided?: boolean; action: () => void}
function copyMenu(copy: MediaCopy): CopyMenuEntry[] {
  const canDetach = copy.verified && (data.value?.copies.length ?? 0) > 1
  return [
    {name: t('originals.transfer'), icon: 'mdi-swap-horizontal', action: () => emit('operate', copy.id, 'transfer')},
    {name: t('originals.rename'), icon: 'mdi-pencil', action: () => emit('operate', copy.id, 'rename')},
    {name: t('originals.move'), icon: 'mdi-folder-move', action: () => emit('operate', copy.id, 'move')},
    ...(canDetach ? [{name: t('copies.detach'), icon: 'mdi-link-off', divided: true, disabled: pending.value || loading.value, action: () => { void detach(copy.id) }}] : []),
    {name: t('originals.delete'), icon: 'mdi-delete', color: 'red', divided: !canDetach, action: () => emit('operate', copy.id, 'delete')},
  ]
}
const downloading = ref('')
const copiedId = ref('')
let copyTimer: ReturnType<typeof setTimeout> | undefined
async function copyPath(copy: MediaCopy) {
  try {
    await navigator.clipboard.writeText(copyDisplayPath(copy.path))
    copiedId.value = copy.id
    clearTimeout(copyTimer)
    copyTimer = setTimeout(() => { if (copiedId.value === copy.id) copiedId.value = '' }, 1500)
  } catch { /* clipboard unavailable */ }
}
async function download(id: string) {
  const current = generation
  downloading.value = id; error.value = ''
  try { await downloadMediaCopy(props.mediaId, id) }
  catch { if (current === generation) error.value = t('copies.errors.download_failed') }
  finally { if (current === generation) downloading.value = '' }
}
const attach = async () => {
  if (!localPath.value.trim() || pending.value) return
  checking.value = true
  try { await action(() => api.attachLocal(props.mediaId, localPath.value.trim()), true) } finally { checking.value = false }
}
onBeforeUnmount(() => { generation++; clearTimeout(copyTimer) })
watch([() => props.mediaId, () => app.dbPath, () => app.localhost], () => {
  generation++; browseOpen.value = false; data.value = undefined; localPath.value = ''; pending.value = false; downloading.value = ''; error.value = ''
  void load()
}, {immediate: true})
</script>

<style scoped lang="scss">
.media-copies {
  --copies-control-height: 34px;
  margin-bottom: 8px;
  font-size: .8125rem;
  :deep(.v-expansion-panel-text__wrapper) { padding: 0; }
  &__section-icon { color: rgb(var(--v-theme-primary)); }
  &__heading { font-size: .75rem; font-weight: 500; line-height: 1.2; }
  &__chevron { opacity: .65; }
  &__count { padding: 0 8px; border-radius: 7px; line-height: 18px; background: rgba(var(--v-theme-primary), .09); color: rgb(var(--v-theme-primary)); font-size: .6875rem; font-weight: 600; font-variant-numeric: tabular-nums; }
  &__body { display: grid; grid-template-columns: minmax(0, 1fr); gap: 8px; border-top: 1px solid rgba(var(--v-theme-primary), .1); padding: 10px; }
  // In its own dialog the panel needs no frame: the dialog card already is one.
  &--standalone { margin-bottom: 0; }
  &--standalone > :deep(.v-expansion-panel) { overflow: visible; border: 0; border-radius: 0 !important; background: none; box-shadow: none; }
  &--standalone &__body { padding: 0; border-top: 0; }
  :deep(.v-field) { font-size: .75rem; --v-field-padding-start: 10px; --v-field-padding-end: 10px; }
  :deep(.v-field__input) { min-height: var(--copies-control-height); padding-block: 6px; line-height: 22px; }
  :deep(.v-field__append-inner) { padding-top: 0; align-items: center; }
  :deep(.v-field__outline) { --v-field-border-opacity: .18; }
  &__list { display: grid; gap: 6px; min-width: 0; padding: 0; margin: 0; list-style: none; }
  &__copy { display: flex; align-items: center; gap: 10px; min-width: 0; padding: 8px 10px; border: 1px solid rgba(var(--v-theme-on-surface), .06); border-radius: 12px; background: rgba(var(--v-theme-on-surface), .035); transition: border-color .15s ease, background-color .15s ease; }
  &__copy:hover { border-color: rgba(var(--v-theme-primary), .22); background: rgba(var(--v-theme-on-surface), .05); }
  &__copy--preferred { border-color: rgba(var(--v-theme-primary), .35); background: rgba(var(--v-theme-primary), .07); }
  &__copy--preferred:hover { border-color: rgba(var(--v-theme-primary), .48); background: rgba(var(--v-theme-primary), .09); }
  &__provider-icon { display: grid; place-items: center; flex-shrink: 0; width: 32px; height: 32px; border-radius: 9px; color: rgb(var(--v-theme-primary)); background: rgba(var(--v-theme-primary), .1); }
  &__copy-content { flex: 1; min-width: 0; }
  &__copy-heading { display: flex; align-items: center; flex-wrap: wrap; gap: 2px 8px; line-height: 1.5; }
  &__provider { font-size: .8125rem; font-weight: 600; }
  &__availability, &__verification { display: inline-flex; align-items: center; gap: 5px; font-size: .6875rem; }
  &__availability { padding: 0 7px; border-radius: 999px; background: rgba(var(--v-theme-on-surface), .06); }
  &__verification { color: rgba(var(--v-theme-on-surface), .65); }
  &__status-dot { width: 6px; height: 6px; border-radius: 50%; background: currentColor; }
  &__badge { padding: 0 7px; border-radius: 999px; background: rgba(var(--v-theme-primary), .14); color: rgb(var(--v-theme-primary)); font-size: .6875rem; font-weight: 500; }
  &__size { font-size: .75rem; font-variant-numeric: tabular-nums; color: rgba(var(--v-theme-on-surface), .7); white-space: nowrap; }
  &__path { margin-top: 2px; font-size: .6875rem; line-height: 1.45; color: rgba(var(--v-theme-on-surface), .65); user-select: text; }
  // The whole path is secondary text here; the source name above it leads.
  &__path :deep(.compact-path__folder), &__path :deep(.compact-path__name) { color: inherit; opacity: 1; }
  &__actions { display: flex; flex-shrink: 0; gap: 2px; }
  &__action { width: 28px; height: 28px; color: rgba(var(--v-theme-on-surface), .6); }
  &__action:hover, &__action--active { color: rgb(var(--v-theme-primary)); }
  &__automatic { margin: 0 2px; font-size: .6875rem; color: rgba(var(--v-theme-on-surface), .6); }
  &__add-fields { display: flex; align-items: center; gap: 8px; }
  &__add-fields > .v-input { min-width: 0; }
  &__attach { flex-shrink: 0; height: var(--copies-control-height); border-radius: 8px; font-size: .75rem; letter-spacing: 0; }
  &__checking { margin: 8px 0 0; font-size: .75rem; color: rgba(var(--v-theme-on-surface), .65); }
  &__error { font-size: .75rem; }
  &__search-row { position: relative; }
  &__help { position: absolute; inset-block-start: 0; inset-inline-end: 6px; z-index: 1; display: flex; align-items: center; height: 30px; }
  &__section { margin: 0; }
  &__section :deep(.v-expansion-panel-title__overlay) { display: none; }
  &__search-row &__section :deep(.v-expansion-panel-title) { padding-inline-end: 36px; }
  &__add, &__discovery { padding: 8px 10px 10px; border-top: 1px solid rgba(var(--v-theme-primary), .1); }
  @media (max-width: 599px) {
    &__copy { flex-wrap: wrap; }
    &__copy-content { flex-basis: calc(100% - 42px); }
    &__actions { margin-inline-start: auto; }
    &__action { width: 36px; height: 36px; }
    &__add-fields { align-items: stretch; flex-direction: column; }
  }
}
</style>
