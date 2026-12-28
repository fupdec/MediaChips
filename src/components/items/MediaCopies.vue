<template>
  <section class="media-copies" :class="{'media-copies--embedded': !standalone}" :aria-label="heading">
    <div class="media-copies__body">
      <v-progress-linear v-if="loading && !data" indeterminate color="primary" rounded :aria-label="heading" />
      <template v-if="data">
        <template v-for="group in groups" :key="group.title">
          <h4 v-if="group.title" class="media-copies__title">
            <v-icon size="15" class="media-copies__section-icon" aria-hidden="true">mdi-file-multiple-outline</v-icon>
            <span class="media-copies__heading">{{ t(group.title) }}</span>
            <span class="edit-panel-badge">{{ group.files.length }}</span>
          </h4>
          <ul class="media-copies__list">
            <li v-for="copy in group.files" :key="copy.id" class="media-copies__copy" :class="{'media-copies__copy--preferred': copy.id === data.preferredId}">
              <span class="media-copies__provider-icon" aria-hidden="true"><v-icon size="20">{{ providerIcon(copy.provider) }}</v-icon></span>
              <div class="media-copies__copy-content">
                <div class="media-copies__copy-heading">
                  <span class="media-copies__provider" :title="canSaveOffline(copy) ? media.pathSourceName || (!multiple && media.sourceNames) || undefined : undefined">{{ providerLabel(copy.provider) }}</span>
                  <span class="media-copies__availability" :class="availabilityColor(copy.availability) && `text-${availabilityColor(copy.availability)}`">
                    <span class="media-copies__status-dot" aria-hidden="true" />
                    {{ copy.availability === 'unknown' ? t('copies.availability_unknown') : t('sources.catalog.states.' + copy.availability) }}
                  </span>
                  <span v-if="multiple && (standalone || !copy.primary) && copy.size" class="media-copies__size">{{ getReadableFileSize(copy.size) }}</span>
                  <v-icon v-if="multiple && (standalone || !copy.primary) && copy.verified && copy.relationship !== 'version'" class="media-copies__verified" size="15" color="success"
                    role="img" v-tooltip:top="verificationLabel(copy)" :aria-label="verificationLabel(copy)">mdi-check-decagram-outline</v-icon>
                  <span v-else-if="multiple && (standalone || !copy.primary)" class="media-copies__verification">
                    <v-icon size="14" :color="copy.relationship === 'version' ? 'info' : undefined" aria-hidden="true">{{ copy.relationship === 'version' ? 'mdi-file-compare' : 'mdi-shield-outline' }}</v-icon>
                    {{ verificationLabel(copy) }}
                  </span>
                  <span v-if="multiple && copy.primary" class="media-copies__badge media-copies__badge--main">{{ t('originals.main_file') }}</span>
                  <span v-if="multiple && copy.id === data.preferredId" class="media-copies__badge">{{ t('copies.preferred') }}</span>
                </div>
                <div class="media-copies__path">
                  <CompactPath :path="copyDisplayPath(copy.path)" />
                </div>
              </div>
              <div class="media-copies__actions">
                <v-btn v-if="needsRelink(copy)" type="button" class="media-copies__relink" color="primary" variant="tonal" size="small"
                  prepend-icon="mdi-file-link-outline" v-tooltip:top="t('media.relink.locate')" @click="pathDialogs?.relink()">{{ t('copyDiscovery.compact.relink') }}</v-btn>
                <v-btn v-if="multiple && (copy.verified || copy.id === data.preferredId)" class="media-copies__action" :class="{'media-copies__action--active': copy.id === data.preferredId}"
                  :icon="copy.id === data.preferredId ? 'mdi-star' : 'mdi-star-outline'" variant="text" size="small" :aria-pressed="copy.id === data.preferredId"
                  v-tooltip:top="t(copy.id === data.preferredId ? 'copies.unprefer' : 'copies.prefer')" :aria-label="t('copies.prefer') + ': ' + copyDisplayPath(copy.path)"
                  :disabled="pending || loading" @click="prefer(copy.id === data.preferredId ? null : copy.id)" />
                <v-btn v-if="isLocalFile(copy)" class="media-copies__action" icon="mdi-folder-open-outline" variant="text" size="small"
                  v-tooltip:top="t('media.file_path.open_directory')" :aria-label="t('media.file_path.open_directory') + ': ' + copyDisplayPath(copy.path)"
                  @click="openFolder(copy)" />
                <MediaOfflineCopy v-if="canSaveOffline(copy)" :media-id="mediaId" class="media-copies__action" />
                <v-btn class="media-copies__action" :class="{'media-copies__action--active': copiedId === copy.id}"
                  :icon="copiedId === copy.id ? 'mdi-check' : 'mdi-content-copy'" variant="text" size="small"
                  v-tooltip:top="t('common.copy_path')" :aria-label="t('common.copy_path') + ': ' + copyDisplayPath(copy.path)"
                  @click="copyPath(copy)" />
                <v-menu v-if="copyMenu(copy).length" location="bottom end" :offset="4" min-width="180" :transition="false">
                  <template #activator="{props: menuProps}">
                    <v-btn v-bind="menuProps" class="media-copies__action" :loading="downloading === copy.id" icon="mdi-dots-vertical" variant="text" size="small" v-tooltip:top="t('common.more')" :aria-label="t('common.more') + ': ' + copyDisplayPath(copy.path)" />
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
        </template>
        <p v-if="data.preferredId === null && multiple" class="media-copies__automatic">{{ t('copies.preferred') }}: {{ t('copies.automatic') }}</p>
        <div class="media-copies__add-row">
          <v-expansion-panels class="media-copies__section edit-deck-panel" variant="accordion" :model-value="addOpen ? 0 : undefined" @update:model-value="onAddPanel">
            <v-expansion-panel elevation="0">
              <v-expansion-panel-title class="media-copies__header" hide-actions v-slot="{expanded}">
                <EditPanelTitle :expanded="expanded" icon="mdi-file-plus-outline" :label="t('copies.add')" />
              </v-expansion-panel-title>
              <v-expansion-panel-text>
                <div class="media-copies__add">
                  <h4 class="media-copies__subheading">{{ t('copies.add_local') }}</h4>
                  <form @submit.prevent="attach">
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
                  <h4 class="media-copies__subheading">{{ t('copyDiscovery.title') }}</h4>
                  <MediaCopyDiscovery
                    :media-id="mediaId"
                    :show-heading="false"
                    compact
                    minimal
                    collapse-history
                    @changed="load"
                    @active="onDiscoveryActive"
                  />
                </div>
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
        <DialogBrowseFolder v-model="browseOpen" :file-extensions="fileExtensions" :initial-path="parentFolder(localPath.trim())"
          :header="t('copies.add_local')" :z-index="2700" persistent @confirm="([path]) => { localPath = path }" />
      </template>
      <v-alert v-if="error" type="error" variant="tonal" density="compact" class="media-copies__error" role="alert">{{ error }}</v-alert>
    </div>
    <FilePathEditing v-if="primary" ref="pathDialogs" :media="primaryMedia" @update="onPathUpdate" />
  </section>
</template>
<script setup lang="ts">
import EditPanelTitle from './EditPanelTitle.vue'
import {computed, inject, onBeforeUnmount, ref, watch} from 'vue'
import MediaCopyDiscovery from './MediaCopyDiscovery.vue'
import FilePathEditing from './FilePathEditing.vue'
import DialogBrowseFolder from '@/components/dialogs/DialogBrowseFolder.vue'
import MediaOfflineCopy from './MediaOfflineCopy.vue'
import CompactPath from '@/components/elements/CompactPath.vue'
import {getReadableFileSize} from '@/services/formatUtils'
import {useI18n} from 'vue-i18n'
import {combineMediaTypeExtensions, parseMediaTypeExtensions} from '@/utils/mediaType'
import {parentFolder} from '@/utils/folderPath'
import {useSettingsStore} from '@/stores/settings'
import {useAppStore} from '@/stores/app'
import {mediaCopiesApi as api, downloadMediaCopy} from '@/services/typedApi/mediaCopies'
import {COPY_PROVIDER_ICONS, copyDisplayPath} from '@/services/originalCopyChoice'
import {canSaveOffline, isLocalFile, mediaFileActions, needsRelink, type MediaFileAction} from '@/services/mediaFileActions'
import {openPath} from '@/services/shellService'
import {useItemsListSync} from '@/composable/itemsListSync'
import type {MediaItem} from '@/types/stores'
import {additionalFileCountKey, mediaFileGroups} from './mediaFileGroups'
import type {MediaCopy, MediaCopies} from '@shared/mediaCopies'
import type {OriginalOperation} from '@shared/originalOperations'
const props = defineProps<{media: MediaItem; /** Shown in its own dialog, which has the title and the frame. */ standalone?: boolean}>()
const emit = defineEmits<{operate: [copyId: string, kind: OriginalOperation['kind']]; pathChange: [media: MediaItem]}>()
const mediaId = computed(() => Number(props.media.id))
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
const additionalFileCount = inject(additionalFileCountKey, null)
if (additionalFileCount && !props.standalone) {
  watch(() => data.value?.copies.length, total => {
    additionalFileCount.value = Math.max(0, (total ?? 0) - 1)
  }, {immediate: true})
  onBeforeUnmount(() => { additionalFileCount.value = 0 })
}
const groups = computed(() => mediaFileGroups(data.value?.copies ?? [], props.standalone))
const multiple = computed(() => (data.value?.copies.length ?? 0) > 1)
const heading = computed(() => t(multiple.value ? 'copies.files' : 'copies.file'))
const primary = computed(() => data.value?.copies.find(copy => copy.primary))
/** The list is newer than the card held by the dialog; a remote card path also carries a revision, so it stays. */
const primaryMedia = computed((): MediaItem => primary.value?.provider === 'local' ? {...props.media, path: primary.value.path} : props.media)
const pathDialogs = ref<InstanceType<typeof FilePathEditing>>()
const loading = ref(false)
const pending = ref(false)
const checking = ref(false)
const localPath = ref('')
const browseOpen = ref(false)
const fileExtensions = computed(() => parseMediaTypeExtensions(combineMediaTypeExtensions(app.mediaTypes)))
const error = ref('')
const discoveryActive = ref(false)
const addUserOpen = ref(false)
// The search stays visible while its job runs.
const addOpen = computed(() => discoveryActive.value || addUserOpen.value)
let generation = 0
function onDiscoveryActive(active: boolean) { discoveryActive.value = active }
function onAddPanel(value: unknown) { if (!discoveryActive.value) addUserOpen.value = value === 0 }
const showError = (err: unknown) => {
  const code = (err as {response?: {data?: {code?: string}}})?.response?.data?.code || 'failed'
  error.value = t(te(`copies.errors.${code}`) ? `copies.errors.${code}` : 'copies.errors.failed')
}
async function load() {
  const current = generation
  loading.value = true; error.value = ''
  try { const response = await api.list(mediaId.value); if (current === generation) data.value = response.data }
  catch (err) { if (current === generation) showError(err) }
  finally { if (current === generation) loading.value = false }
}
function onPathUpdate(media: MediaItem) {
  emit('pathChange', media)
  void load()
}
const openFolder = (copy: MediaCopy) => { void openPath(copy.path, true).catch(() => { /* openPath reports it */ }) }
defineExpose({refresh: load, primaryPath: () => primary.value?.provider === 'local' ? primary.value.path : undefined})
async function action(run: () => ReturnType<typeof api.list>, refresh = false) {
  if (pending.value) return
  const current = generation
  pending.value = true; error.value = ''
  try {
    const response = await run()
    if (current !== generation) return
    data.value = response.data
    if (refresh) { localPath.value = ''; sync.getItemsFromDb({ids: [mediaId.value], type: 'media'}) }
  } catch (err) { if (current === generation) showError(err) }
  finally { if (current === generation) pending.value = false }
}
const prefer = (id: string | null) => action(() => api.prefer(mediaId.value, id))
const detach = (id: string) => action(() => api.detach(mediaId.value, id), true)
interface CopyMenuEntry {name: string; icon: string; color?: string; disabled?: boolean; divided?: boolean; action: () => void}
const menuEntries: Record<MediaFileAction, (copy: MediaCopy) => CopyMenuEntry> = {
  editPath: () => ({name: t('media.file_path.edit_path'), icon: 'mdi-folder-edit', action: () => { void pathDialogs.value?.editPath() }}),
  rename: copy => ({name: t('originals.rename'), icon: 'mdi-pencil', action: () => emit('operate', copy.id, 'rename')}),
  move: copy => ({name: t('originals.move'), icon: 'mdi-folder-move', action: () => emit('operate', copy.id, 'move')}),
  relink: () => ({name: t('media.relink.locate'), icon: 'mdi-file-link-outline', action: () => pathDialogs.value?.relink()}),
  download: copy => ({name: t('copies.download'), icon: 'mdi-download-outline', disabled: !!downloading.value, action: () => { void download(copy.id) }}),
  transfer: copy => ({name: t('originals.transfer'), icon: 'mdi-swap-horizontal', action: () => emit('operate', copy.id, 'transfer')}),
  detach: copy => ({name: t('copies.detach'), icon: 'mdi-link-off', disabled: pending.value || loading.value, action: () => { void detach(copy.id) }}),
  delete: copy => ({name: t('originals.delete'), icon: 'mdi-delete', color: 'red', action: () => emit('operate', copy.id, 'delete')}),
}
/** What removes the file or its link is set apart from the rest. */
function copyMenu(copy: MediaCopy): CopyMenuEntry[] {
  const actions = mediaFileActions(copy, multiple.value)
  const divider = actions.findIndex(action => action === 'detach' || action === 'delete')
  const entries: CopyMenuEntry[] = actions.map((action, index) => ({...menuEntries[action](copy), divided: index > 0 && index === divider}))
  if (copy.provider !== 'local') {
    entries.unshift({name: t('common.copy_uri'), icon: 'mdi-link-variant', action: () => copyPath(copy, true)})
  }
  return entries
}
const downloading = ref('')
const copiedId = ref('')
let copyTimer: ReturnType<typeof setTimeout> | undefined
async function copyPath(copy: MediaCopy, original = false) {
  try {
    await navigator.clipboard.writeText(original ? copy.path : copyDisplayPath(copy.path))
    copiedId.value = copy.id
    clearTimeout(copyTimer)
    copyTimer = setTimeout(() => { if (copiedId.value === copy.id) copiedId.value = '' }, 1500)
  } catch { /* clipboard unavailable */ }
}
async function download(id: string) {
  const current = generation
  downloading.value = id; error.value = ''
  try { await downloadMediaCopy(mediaId.value, id) }
  catch { if (current === generation) error.value = t('copies.errors.download_failed') }
  finally { if (current === generation) downloading.value = '' }
}
const attach = async () => {
  if (!localPath.value.trim() || pending.value) return
  checking.value = true
  try { await action(() => api.attachLocal(mediaId.value, localPath.value.trim()), true) } finally { checking.value = false }
}
onBeforeUnmount(() => { generation++; clearTimeout(copyTimer) })
watch([mediaId, () => app.dbPath, () => app.localhost], () => {
  generation++; browseOpen.value = false; data.value = undefined; localPath.value = ''; pending.value = false; downloading.value = ''; error.value = ''; addUserOpen.value = false; discoveryActive.value = false
  void load()
}, {immediate: true})
watch([mediaId, () => props.media.path], ([id], [oldId]) => { if (id === oldId) void load() })
</script>

<style scoped lang="scss">
.media-copies {
  --copies-control-height: 34px;
  font-size: .8125rem;
  :deep(.v-expansion-panel-text__wrapper) { padding: 0; }
  &__title { display: flex; align-items: center; gap: 6px; min-height: 30px; margin: 0; padding: 0 2px; }
  &__section-icon { color: rgb(var(--v-theme-primary)); }
  &__heading { font-size: .75rem; font-weight: 500; line-height: 1.2; }
  &__body { display: grid; grid-template-columns: minmax(0, 1fr); gap: 8px; }
  &--embedded &__body { border-top: 1px solid rgba(var(--v-theme-primary), .1); padding: 10px; }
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
  &__availability, &__size { padding: 0 7px; border-radius: 999px; background: rgba(var(--v-theme-on-surface), .06); }
  &__verification { color: rgba(var(--v-theme-on-surface), .65); }
  &__status-dot { width: 6px; height: 6px; border-radius: 50%; background: currentColor; }
  &__badge { padding: 0 7px; border-radius: 999px; background: rgba(var(--v-theme-primary), .14); color: rgb(var(--v-theme-primary)); font-size: .6875rem; font-weight: 500; }
  &__badge--main { background: rgba(var(--v-theme-on-surface), .06); color: rgba(var(--v-theme-on-surface), .7); }
  &__size { font-size: .6875rem; font-variant-numeric: tabular-nums; color: rgba(var(--v-theme-on-surface), .7); white-space: nowrap; }
  &__path { margin-top: 2px; font-size: .6875rem; line-height: 1.45; color: rgba(var(--v-theme-on-surface), .5); user-select: text; }
  // The whole path is secondary text here; the source name above it leads.
  &__path :deep(.compact-path__folder), &__path :deep(.compact-path__name) { color: inherit; opacity: 1; }
  &__actions { display: flex; align-items: center; flex-shrink: 0; gap: 2px; }
  &__action { width: 28px; height: 28px; color: rgba(var(--v-theme-on-surface), .6); }
  &__action:hover, &__action--active { color: rgb(var(--v-theme-primary)); }
  // The edit dialog otherwise makes every text button at least 36–40px tall.
  &__relink { height: 28px; min-height: 28px !important; min-width: 0; margin-inline-end: 4px; padding: 0 10px; border-radius: 8px; font-size: .75rem !important; letter-spacing: 0; text-transform: none; text-decoration: none; }
  &__relink:hover, &__relink:focus { text-decoration: none; }
  &__relink :deep(.v-btn__prepend) { margin-inline: 0 4px; }
  &__relink :deep(.v-btn__prepend .v-icon) { font-size: 16px; }
  &__automatic { margin: 0 2px; font-size: .6875rem; color: rgba(var(--v-theme-on-surface), .6); }
  &__add-fields { display: flex; align-items: center; gap: 8px; }
  &__add-fields > .v-input { min-width: 0; }
  &__attach { flex-shrink: 0; height: var(--copies-control-height); border-radius: 8px; font-size: .75rem; letter-spacing: 0; }
  &__checking { margin: 8px 0 0; font-size: .75rem; color: rgba(var(--v-theme-on-surface), .65); }
  &__error { font-size: .75rem; }
  &__add-row { position: relative; }
  &__help { position: absolute; inset-block-start: 0; inset-inline-end: 6px; z-index: 1; display: flex; align-items: center; height: 30px; }
  &__section { margin: 0; }
  &__section :deep(.v-expansion-panel-title__overlay) { display: none; }
  &__add-row &__section :deep(.v-expansion-panel-title) { padding-inline-end: 36px; }
  &__add { display: grid; grid-template-columns: minmax(0, 1fr); gap: 8px; padding: 10px; border-top: 1px solid rgba(var(--v-theme-primary), .1); }
  &__subheading { margin: 0; font-size: .75rem; font-weight: 500; color: rgba(var(--v-theme-on-surface), .7); }
  &__subheading:not(:first-child) { margin-top: 6px; }
  @media (max-width: 599px) {
    &__copy { flex-wrap: wrap; }
    &__copy-content { flex-basis: calc(100% - 42px); }
    &__actions { margin-inline-start: auto; }
    &__action { width: 36px; height: 36px; }
    &__add-fields { align-items: stretch; flex-direction: column; }
  }
}
</style>
