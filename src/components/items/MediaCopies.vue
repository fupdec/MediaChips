<template>
  <v-expansion-panels class="media-copies mb-2" variant="accordion" v-model="expandedPanel">
    <v-expansion-panel elevation="0" @group:selected="onExpanded">
      <v-expansion-panel-title v-if="!initiallyExpanded" class="media-copies__header" hide-actions v-slot="{expanded}">
        <v-icon size="16" class="media-copies__chevron" aria-hidden="true">{{ expanded ? 'mdi-chevron-up' : 'mdi-chevron-down' }}</v-icon>
        <v-icon size="15" class="media-copies__section-icon" aria-hidden="true">mdi-file-multiple-outline</v-icon>
        <span class="media-copies__heading">{{ t('copies.title') }}</span>
        <span v-if="data" class="media-copies__count" aria-hidden="true">{{ data.copies.length }}</span>
      </v-expansion-panel-title>
      <v-expansion-panel-text>
        <div class="media-copies__body" :class="{'media-copies__body--standalone': initiallyExpanded}">
          <v-progress-linear v-if="loading" indeterminate color="primary" rounded :aria-label="t('copies.title')" />
          <template v-if="data">
            <ul class="media-copies__list">
              <li v-for="copy in data.copies" :key="copy.id" class="media-copies__copy" :class="{'media-copies__copy--preferred': copy.id === data.preferredId}">
                <span class="media-copies__provider-icon" aria-hidden="true"><v-icon size="20">{{ providerIcon(copy.provider) }}</v-icon></span>
                <div class="media-copies__copy-content">
                  <div class="media-copies__copy-heading">
                    <span class="media-copies__provider">{{ providerLabel(copy.provider) }}</span>
                    <span class="media-copies__availability" :class="availabilityColor(copy.availability) && `text-${availabilityColor(copy.availability)}`">
                      <span class="media-copies__status-dot" aria-hidden="true" />
                      {{ t('sources.catalog.states.' + copy.availability) }}
                    </span>
                    <v-icon v-if="copy.verified && copy.relationship !== 'version'" class="media-copies__verified" size="15" color="success"
                      role="img" :title="verificationLabel(copy)" :aria-label="verificationLabel(copy)">mdi-check-decagram-outline</v-icon>
                    <span v-else class="media-copies__verification">
                      <v-icon size="14" :color="copy.relationship === 'version' ? 'info' : undefined" aria-hidden="true">{{ copy.relationship === 'version' ? 'mdi-file-compare' : 'mdi-shield-outline' }}</v-icon>
                      {{ verificationLabel(copy) }}
                    </span>
                    <span v-if="copy.id === data.preferredId" class="media-copies__badge">{{ t('copies.preferred') }}</span>
                    <span v-if="copy.size" class="media-copies__size">{{ getReadableFileSize(copy.size) }}</span>
                  </div>
                  <CompactPath class="media-copies__path" :path="copyDisplayPath(copy.path)" />
                </div>
                <div class="media-copies__actions">
                  <v-btn v-if="copy.id === data.preferredId || (copy.verified && data.copies.length > 1)" class="media-copies__action" :class="{'media-copies__action--active': copy.id === data.preferredId}"
                    :icon="copy.id === data.preferredId ? 'mdi-star' : 'mdi-star-outline'" variant="text" size="small" :aria-pressed="copy.id === data.preferredId"
                    :title="t(copy.id === data.preferredId ? 'copies.unprefer' : 'copies.prefer')" :aria-label="t('copies.prefer') + ': ' + copyDisplayPath(copy.path)"
                    :disabled="pending || loading" @click="prefer(copy.id === data.preferredId ? null : copy.id)" />
                  <v-btn class="media-copies__action" :class="{'media-copies__action--active': copiedId === copy.id}"
                    :icon="copiedId === copy.id ? 'mdi-check' : 'mdi-content-copy'" variant="text" size="small"
                    :title="t('common.copy_path')" :aria-label="t('common.copy_path') + ': ' + copyDisplayPath(copy.path)"
                    @click="copyPath(copy)" />
                  <v-btn class="media-copies__action" icon="mdi-download-outline" variant="text" size="small" :title="t('copies.download')" :aria-label="t('copies.download') + ': ' + copyDisplayPath(copy.path)" :loading="downloading === copy.id" :disabled="!!downloading" @click="download(copy.id)" />
                  <v-btn class="media-copies__action" icon="mdi-file-cog-outline" variant="text" size="small" :title="t('copies.operate')" :aria-label="t('copies.operate') + ': ' + copyDisplayPath(copy.path)" @click="emit('operate', copy.id)" />
                  <v-menu location="bottom end">
                    <template #activator="{props: menuProps}">
                      <v-btn v-bind="menuProps" class="media-copies__action" icon="mdi-dots-vertical" variant="text" size="small" :title="t('common.more')" :aria-label="t('common.more') + ': ' + copyDisplayPath(copy.path)" />
                    </template>
                    <v-list density="compact" slim class="media-copies__menu">
                      <v-list-item prepend-icon="mdi-swap-horizontal" :title="t('originals.transfer')" @click="emit('operate', copy.id, 'transfer')" />
                      <v-list-item prepend-icon="mdi-pencil-outline" :title="t('originals.rename')" @click="emit('operate', copy.id, 'rename')" />
                      <v-list-item prepend-icon="mdi-folder-move-outline" :title="t('originals.move')" @click="emit('operate', copy.id, 'move')" />
                      <v-divider class="my-1" />
                      <v-list-item v-if="copy.verified && data.copies.length > 1" prepend-icon="mdi-link-off" :title="t('copies.detach')" :disabled="pending || loading" @click="detach(copy.id)" />
                      <v-list-item prepend-icon="mdi-trash-can-outline" :title="t('originals.delete')" base-color="error" @click="emit('operate', copy.id, 'delete')" />
                    </v-list>
                  </v-menu>
                </div>
              </li>
            </ul>
            <p v-if="data.preferredId === null && data.copies.length > 1" class="media-copies__automatic">{{ t('copies.preferred') }}: {{ t('copies.automatic') }}</p>
            <slot name="source" />
            <details class="media-copies__section">
              <summary><v-icon size="16" aria-hidden="true">mdi-file-plus-outline</v-icon>{{ t('copies.add_local') }}</summary>
              <form class="media-copies__add" @submit.prevent="attach">
                <div class="media-copies__add-fields">
                  <v-text-field v-model="localPath" :aria-label="t('copies.local_path')" :placeholder="t('copies.local_path')" variant="outlined" rounded="lg" density="compact" hide-details single-line :disabled="pending || loading">
                    <template v-if="fileExtensions.length" #append-inner>
                      <v-btn icon="mdi-folder-search-outline" variant="text" size="x-small" :disabled="pending || loading" :title="t('common.select')" :aria-label="t('common.select')" @click.stop="browseOpen = true" />
                    </template>
                  </v-text-field>
                  <v-btn type="submit" class="media-copies__attach" color="primary" variant="tonal" size="small" :loading="checking" :disabled="!localPath.trim() || pending || loading">{{ t('copies.attach') }}</v-btn>
                </div>
                <p v-if="checking" class="media-copies__checking" role="status">{{ t(settings.copyVerificationSha256 === '1' ? 'copies.checking_full' : 'copies.checking') }}</p>
              </form>
            </details>
            <DialogBrowseFolder v-model="browseOpen" :file-extensions="fileExtensions" :initial-path="parentFolder(localPath.trim())"
              :header="t('copies.add_local')" :z-index="2700" persistent @confirm="([path]) => { localPath = path }" />
            <div class="media-copies__search-row">
              <details class="media-copies__section" :open="discoveryOpen" @toggle="onDiscoveryToggle">
                <summary><v-icon size="16" aria-hidden="true">mdi-folder-search-outline</v-icon>{{ t('copyDiscovery.title') }}</summary>
                <MediaCopyDiscovery
                  class="media-copies__discovery"
                  :media-id="mediaId"
                  :show-heading="false"
                  compact
                  collapse-history
                  @changed="load"
                  @active="onDiscoveryActive"
                />
              </details>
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
import {mediaCopiesApi as api, downloadMediaCopy} from '@/services/typedApi/mediaCopies'
import {COPY_PROVIDER_ICONS, copyDisplayPath} from '@/services/originalCopyChoice'
import {useItemsListSync} from '@/composable/itemsListSync'
import type {MediaCopy, MediaCopies} from '@shared/mediaCopies'
import type {OriginalOperation} from '@shared/originalOperations'
const props = defineProps<{mediaId: number; initiallyExpanded?: boolean}>()
const emit = defineEmits<{operate: [copyId: string, kind?: OriginalOperation['kind']]}>()
const expandedPanel = ref<number | undefined>(props.initiallyExpanded ? 0 : undefined)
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
let generation = 0
function onDiscoveryActive(active: boolean) {
  discoveryForcedOpen.value = active
  // Keep the copies panel and discovery block visible while a job runs.
  if (active) expandedPanel.value = 0
}
function onDiscoveryToggle(event: Event) {
  const details = event.target as HTMLDetailsElement
  if (discoveryForcedOpen.value) {
    details.open = true
    return
  }
  discoveryUserOpen.value = details.open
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
  font-size: .8125rem;
  :deep(.v-expansion-panel) {
    overflow: hidden;
    border: 1px solid rgba(var(--v-theme-primary), .16);
    border-radius: var(--edit-deck-radius, 16px) !important;
    background: rgba(var(--v-theme-primary), .03);
    box-shadow: 0 4px 20px -12px rgba(0, 0, 0, .18);
  }
  :deep(.v-expansion-panel-title) { min-height: 28px; padding: 6px 10px; gap: 6px; justify-content: flex-start; }
  :deep(.v-expansion-panel-text__wrapper) { padding: 0; }
  &__section-icon { color: rgb(var(--v-theme-primary)); }
  &__heading { font-size: .75rem; font-weight: 500; line-height: 1.2; }
  &__chevron { opacity: .65; }
  &__count { padding: 2px 8px; border-radius: 7px; background: rgba(var(--v-theme-primary), .09); color: rgb(var(--v-theme-primary)); font-size: .6875rem; font-weight: 600; font-variant-numeric: tabular-nums; }
  &__body { border-top: 1px solid rgba(var(--v-theme-on-surface), .08); padding: 6px 10px; }
  &__body--standalone { border-top: 0; }
  :deep(.v-field) { font-size: .75rem; --v-field-padding-start: 10px; --v-field-padding-end: 10px; }
  :deep(.v-field__input) { min-height: 28px; padding-block: 3px; line-height: 22px; }
  :deep(.v-field__append-inner) { padding-top: 0; align-items: center; }
  :deep(.v-field__outline) { --v-field-border-opacity: .18; }
  &__list { display: grid; gap: 6px; min-width: 0; padding: 0; margin: 0; list-style: none; }
  &__copy { display: flex; align-items: center; gap: 12px; min-width: 0; padding: 10px 12px; border: 1px solid rgba(var(--v-theme-on-surface), .06); border-radius: 12px; background: rgba(var(--v-theme-on-surface), .035); transition: border-color .15s ease, background-color .15s ease; }
  &__copy:hover { border-color: rgba(var(--v-theme-primary), .22); background: rgba(var(--v-theme-on-surface), .05); }
  &__copy--preferred { border-color: rgba(var(--v-theme-primary), .35); background: rgba(var(--v-theme-primary), .07); }
  &__copy--preferred:hover { border-color: rgba(var(--v-theme-primary), .48); background: rgba(var(--v-theme-primary), .09); }
  &__provider-icon { display: grid; place-items: center; flex-shrink: 0; width: 36px; height: 36px; border-radius: 10px; color: rgb(var(--v-theme-primary)); background: rgba(var(--v-theme-primary), .1); }
  &__copy-content { flex: 1; min-width: 0; }
  &__copy-heading { display: flex; align-items: center; flex-wrap: wrap; gap: 4px 8px; line-height: 1.5; }
  &__provider { font-size: .8125rem; font-weight: 600; }
  &__availability, &__verification { display: inline-flex; align-items: center; gap: 5px; font-size: .6875rem; }
  &__availability { padding: 0 7px; border-radius: 999px; background: rgba(var(--v-theme-on-surface), .06); }
  &__verification { color: rgba(var(--v-theme-on-surface), .65); }
  &__status-dot { width: 6px; height: 6px; border-radius: 50%; background: currentColor; }
  &__badge { padding: 0 7px; border-radius: 999px; background: rgba(var(--v-theme-primary), .14); color: rgb(var(--v-theme-primary)); font-size: .6875rem; font-weight: 500; }
  &__size { margin-inline-start: auto; font-size: .75rem; font-weight: 600; font-variant-numeric: tabular-nums; color: rgba(var(--v-theme-on-surface), .8); white-space: nowrap; }
  &__path { margin-top: 3px; font-size: .75rem; line-height: 1.45; color: rgba(var(--v-theme-on-surface), .65); user-select: text; }
  &__actions { display: flex; flex-shrink: 0; gap: 2px; }
  &__action { width: 30px; height: 30px; color: rgba(var(--v-theme-on-surface), .6); }
  &__action:hover, &__action--active { color: rgb(var(--v-theme-primary)); }
  &__automatic { margin: 6px 2px 0; font-size: .6875rem; color: rgba(var(--v-theme-on-surface), .6); }
  &__add { padding: 4px 0 8px; }
  &__add-fields { display: flex; align-items: center; gap: 10px; }
  &__add-fields > .v-input { min-width: 0; }
  &__attach { flex-shrink: 0; min-height: 30px; border-radius: 8px; font-size: .6875rem; letter-spacing: 0; }
  &__checking { margin: 10px 0 0; font-size: .75rem; color: rgba(var(--v-theme-on-surface), .65); }
  &__error { margin-top: 12px; font-size: .75rem; }
  &__search-row { position: relative; }
  &__help { position: absolute; inset-block-start: 4px; inset-inline-end: 4px; }
  &__section { margin-top: 6px; border-top: 1px solid rgba(var(--v-theme-on-surface), .08); font-size: .75rem; }
  &__section > summary { cursor: pointer; padding: 8px 0 4px; padding-inline-end: 40px; border-radius: 6px; }
  &__section > summary .v-icon { margin-inline: 4px 6px; color: rgb(var(--v-theme-primary)); }
  &__section > summary:focus-visible { outline: 2px solid rgb(var(--v-theme-primary)); outline-offset: -2px; }
  @media (max-width: 599px) {
    &__body { padding: 12px; }
    &__copy { flex-wrap: wrap; }
    &__copy-content { flex-basis: calc(100% - 48px); }
    &__actions { margin-inline-start: auto; }
    &__action { width: 36px; height: 36px; }
    &__add-fields { align-items: stretch; flex-direction: column; }
  }
}
</style>
