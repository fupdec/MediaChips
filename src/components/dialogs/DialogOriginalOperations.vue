<template>
  <v-dialog v-model="visible" :aria-label="t('originals.title')" class="originals-dialog" max-width="960" scrollable>
    <v-card class="operation-dialog originals-workspace" rounded="xl">
      <DialogHeader class="originals-header" :header="t('originals.title')" icon="file-cog-outline" compact closable @close="visible = false" />
      <v-card-text class="operation-body">
        <div class="operation-hero">
          <div class="operation-hero__text">
            <p>{{ t('originals.workspace_hint') }}</p>
          </div>
          <v-chip v-if="mediaIds.length" size="small" variant="tonal" color="primary">{{ t('originals.selected_count', {count: mediaIds.length}) }}</v-chip>
        </div>
        <v-alert v-if="error" type="error" variant="tonal" rounded="lg" class="mb-2" role="alert">{{ error }}</v-alert>
        <v-progress-linear v-if="!source && !error" indeterminate color="primary" class="mb-2" />
        <div class="originals-layout">
          <section class="originals-form" :aria-label="t('originals.action')">
            <div v-if="source" class="originals-source">
              <span class="originals-source__icon" aria-hidden="true">
                <v-icon :title="t('originals.source')" size="18" :icon="source.provider === 'gdrive' ? 'mdi-google-drive' : source.provider === 'nas' ? 'mdi-nas' : 'mdi-folder-outline'" />
              </span>
              <div class="originals-source__text">
                <div class="originals-source__title-row">
                  <strong>{{ source.name || t('originals.providers.' + source.provider) }}</strong>
                  <span class="originals-source__provider">{{ t('originals.providers.' + source.provider) }}</span>
                  <span v-if="!source.writable" class="originals-source__readonly">
                    <v-icon icon="mdi-lock-outline" size="12" aria-hidden="true" />
                    {{ t('originals.read_only') }}
                  </span>
                </div>
                <CompactPath class="originals-source__path" :path="source.path" />
              </div>
              <v-btn
                v-if="source.path"
                class="originals-source__copy"
                :icon="sourceCopied ? 'mdi-check' : 'mdi-content-copy'"
                variant="text"
                size="x-small"
                :title="t('common.copy_path')"
                :aria-label="t('common.copy_path')"
                @click="copySourcePath"
              />
            </div>
            <OriginalCopyPicker v-if="choices.length" :cards="choices" :disabled="pending" @select="chooseCopy" />
            <div class="originals-action-picker">
              <div class="operation-section-heading"><h3>{{ t('originals.action') }}</h3></div>
              <div v-if="safeKinds.length" class="originals-action-group">
                <div class="originals-action-group__label">{{ t('originals.safe_actions') }}</div>
                <div class="originals-actions" role="group" :aria-label="t('originals.safe_actions')">
                  <v-btn v-for="option in safeKinds" :key="option.value" class="originals-action" :class="{'originals-action--selected': kind === option.value}"
                    :color="kind === option.value ? 'primary' : undefined"
                    :variant="kind === option.value ? 'flat' : 'outlined'" :disabled="pending" :aria-pressed="kind === option.value"
                    :aria-label="t('originals.choose_action', {action: option.title})" @click="kind = option.value">
                    <template #prepend><v-icon :icon="actionIcons[option.value]" size="16" /></template>
                    {{ option.title }}
                  </v-btn>
                </div>
              </div>
              <div v-if="dangerousKinds.length" class="originals-action-group originals-action-group--danger">
                <div class="originals-action-group__label">{{ t('originals.dangerous_actions') }}</div>
                <div class="originals-actions" role="group" :aria-label="t('originals.dangerous_actions')">
                  <v-btn v-for="option in dangerousKinds" :key="option.value" class="originals-action" :class="{'originals-action--selected': kind === option.value, 'originals-action--danger': true}"
                    :color="kind === option.value ? 'error' : undefined"
                    :variant="kind === option.value ? 'flat' : 'outlined'" :disabled="pending" :aria-pressed="kind === option.value"
                    :aria-label="t('originals.choose_action', {action: option.title})" @click="kind = option.value">
                    <template #prepend><v-icon :icon="actionIcons[option.value]" size="16" /></template>
                    {{ option.title }}
                  </v-btn>
                </div>
              </div>
            </div>
            <v-alert v-if="!sameConnection && !['download', 'transfer', 'delete'].includes(kind)" type="info" variant="tonal" rounded="lg" class="mb-2">{{ t('originals.same_connection') }}</v-alert>
            <v-alert v-if="source && !source.writable && !['download', 'transfer'].includes(kind)" type="warning" variant="tonal" rounded="lg" class="mb-2">{{ t(source.provider === 'gdrive' ? 'originals.drive_authorization' : 'originals.read_only') }}</v-alert>
            <form class="originals-settings" :class="{'originals-settings--delete': kind === 'delete'}" @submit.prevent="submit">
              <div class="originals-settings__heading">
                <v-icon :icon="actionIcons[kind]" size="18" color="primary" />
                <h3>{{ t('originals.' + kind) }}</h3>
              </div>
              <template v-if="kind === 'transfer'">
                <v-select :menu-props="{contentClass: 'media-detail-select-menu', maxHeight: 260}" :list-props="{density: 'compact', slim: true}" v-model="targetConnection" :items="destinationOptions" :label="t('originals.target_source')" :disabled="pending" variant="outlined" density="compact" hide-details />
                <v-select :menu-props="{contentClass: 'media-detail-select-menu', maxHeight: 260}" :list-props="{density: 'compact', slim: true}" v-model="removeSource" :items="transferModes" :label="t('originals.transfer_mode')" :disabled="pending" variant="outlined" density="compact" hide-details />
                <v-alert icon="mdi-information-outline" variant="tonal" color="primary" rounded="lg" class="text-body-2">{{ t('originals.transfer_hint') }}</v-alert>
                <v-checkbox v-if="removeSource" v-model="confirmDelete" :disabled="pending" color="error" :label="t('originals.confirm_transfer_delete')" hide-details />
              </template>
              <v-text-field v-if="kind !== 'delete'" ref="destinationField" v-model="destination" :disabled="pending" variant="outlined" density="compact" :prepend-inner-icon="kind === 'rename' ? 'mdi-pencil-outline' : 'mdi-folder-outline'"
                :label="t(kind === 'rename' ? 'originals.filename' : 'originals.destination')"
                :hint="kind === 'rename' ? undefined : pickedLabel || t(kind === 'download' || destinationProvider === 'local' ? 'originals.local_path' : destinationProvider === 'gdrive' ? 'originals.drive_path' : 'originals.nas_path')"
                :persistent-hint="kind !== 'rename'">
                <template v-if="canBrowse" #append-inner>
                  <v-btn icon="mdi-folder-search-outline" variant="text" size="small" :disabled="pending"
                    :aria-label="t('video_conversion.choose_folder')" :title="t('video_conversion.choose_folder')" @click.stop="openFolderBrowser" />
                </template>
              </v-text-field>
              <v-text-field v-if="kind === 'mkdir' && source?.provider === 'gdrive'" v-model="newFolderName" :disabled="pending" variant="outlined" density="compact" :label="t('originals.folder_name')" />
              <v-file-input v-if="kind === 'upload'" v-model="files" multiple variant="outlined" density="compact" :label="t('originals.select_files')" :disabled="pending" />
              <v-select :menu-props="{contentClass: 'media-detail-select-menu', maxHeight: 260}" :list-props="{density: 'compact', slim: true}" v-if="kind !== 'delete'" v-model="conflict" :items="conflicts" :label="t('originals.conflict')" :disabled="pending" variant="outlined" density="compact" hide-details />
              <v-alert v-if="kind === 'download'" icon="mdi-information-outline" variant="tonal" color="primary" rounded="lg" class="text-body-2">{{ t('originals.download_hint') }}</v-alert>
              <template v-if="kind === 'delete'">
                <v-alert type="warning" variant="tonal" rounded="lg">
                  {{ t('originals.delete_count', {count: sources.length}) }}
                  <div v-for="row in sources" :key="row.path" class="originals-delete-source">{{ row.name }} · {{ formatDisplayPath(row.path) }}</div>
                </v-alert>
                <v-checkbox v-model="confirmDelete" :disabled="pending" color="error" density="compact" :label="t('originals.confirm_delete')" hide-details />
              </template>
              <div class="originals-submit-bar">
                <v-btn type="submit" class="originals-submit" :prepend-icon="actionIcons[kind]" :color="kind === 'delete' || kind === 'move' ? 'error' : 'primary'" variant="flat" size="small" rounded="lg" :loading="pending" :disabled="!canSubmit">{{ t(kind === 'download' ? 'originals.download_server' : 'originals.' + kind) }}</v-btn>
                <v-btn v-if="kind === 'download' && deviceCopyId" class="originals-submit" prepend-icon="mdi-download-outline" color="primary" variant="tonal" size="small" rounded="lg" :disabled="pending" @click="downloadToDevice">{{ t('originals.download_device') }}</v-btn>
              </div>
            </form>
          </section>
          <section class="originals-history" :aria-label="t('originals.history')">
            <div class="operation-section-heading">
              <h3><v-icon icon="mdi-history" size="19" class="mr-2" />{{ t('originals.history') }}</h3>
              <v-chip size="x-small" variant="tonal">{{ history.length }}</v-chip>
            </div>
            <p class="originals-history__hint">{{ t('originals.history_hint') }}</p>
            <v-alert v-if="jobs.some(job => job.state === 'awaiting_upload')" type="info" variant="tonal" rounded="lg" class="mb-2">{{ t('originals.resume_upload') }}</v-alert>
            <div v-if="!history.length" class="operation-empty">
              <div class="operation-empty__icon"><v-icon icon="mdi-tray-arrow-down" size="30" /></div>
              <h3>{{ t('originals.empty_title') }}</h3>
              <p>{{ t('originals.empty_hint') }}</p>
            </div>
            <article v-for="job in history" :key="job.id" class="originals-job">
              <div class="originals-job__heading">
                <v-chip :color="stateColor(job.state)" :prepend-icon="stateIcon(job.state)" size="small" variant="tonal">
                  <span role="status">{{ t('originals.states.' + job.state) }} · {{ job.items.filter(item => item.state === 'completed' || item.state === 'skipped').length }} / {{ job.items.length }}</span>
                </v-chip>
                <time :datetime="job.createdAt">{{ jobDate(job.createdAt) }}</time>
              </div>
              <div v-for="item in job.items" :key="item.id" class="originals-job__item">
                <div class="originals-job__name"><v-icon :icon="actionIcons[item.kind]" size="17" /><strong>{{ t(isDeviceDownload(job.id) ? 'originals.download_device' : 'originals.' + item.kind) }}</strong></div>
                <div class="originals-job__path">{{ item.transfer?.destination?.key || item.target?.key || item.source?.key || item.mediaId }}</div>
                <v-progress-linear :model-value="item.state === 'completed' || item.state === 'skipped' ? 100 : item.total ? Math.min(99, item.bytes / item.total * 100) : 0" :indeterminate="item.state === 'running' && !item.total" :color="stateColor(item.state)" height="4" rounded class="my-1" />
                <div class="originals-job__progress"><span>{{ t('originals.item_states.' + item.state) }}</span><span v-if="item.total || item.bytes">{{ getReadableFileSize(item.bytes) }} / {{ getReadableFileSize(item.total) }}</span></div>
                <div v-if="item.error" class="originals-job__error text-error" role="alert"><v-icon icon="mdi-alert-circle-outline" size="16" />{{ errorText(item.error) }}</div>
                <v-file-input v-if="job.state === 'awaiting_upload' && item.kind === 'upload' && !item.readyUpload" variant="outlined" density="compact" class="mt-2" :label="t('originals.reselect_file')" :disabled="pending" @update:model-value="resumeUpload(job, item.id, $event)" />
              </div>
              <v-btn v-if="job.state === 'failed' || job.state === 'interrupted'" size="small" variant="tonal" color="primary" prepend-icon="mdi-restart" :disabled="pending" @click="retry(job.id)">{{ t('originals.retry') }}</v-btn>
              <v-btn v-if="job.state === 'running' || job.state === 'queued'" size="small" variant="text" prepend-icon="mdi-stop-circle-outline" :disabled="pending" @click="cancel(job.id)">{{ t('common.cancel') }}</v-btn>
            </article>
          </section>
        </div>
      </v-card-text>
      <div class="operation-footer"><v-icon icon="mdi-card-text-outline" size="17" /><span>{{ t('originals.metadata_hint') }}</span></div>
    </v-card>
    <DialogBrowseFolder v-if="folderBrowse" v-model="folderBrowserOpen" :initial-path="folderBrowse.initialPath" :directory-loader="folderBrowse.loader"
      :path-titles="folderBrowse.titles" :header="t('video_conversion.choose_folder')" :z-index="2700" persistent @confirm="onFolderPicked" />
  </v-dialog>
</template>
<script setup lang="ts">
import {formatDisplayPath} from '@/utils/displayPath'
import {computed, nextTick, onBeforeUnmount, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import DialogBrowseFolder from './DialogBrowseFolder.vue'
import OriginalCopyPicker from './OriginalCopyPicker.vue'
import {apiClient} from '@/services/apiClient'
import {browseDriveFolder, browseLocalFolder, browseNasFolder, type OriginalFolderBrowse} from '@/services/originalFolderBrowse'
import {joinFolder as join, parentFolder as parent} from '@/utils/folderPath'
import type {NasConnection} from '@shared/nas'
import {copyChoices, validChoices} from '@/services/originalCopyChoice'
import {downloadMediaCopy} from '@/services/typedApi/mediaCopies'
import {trackOriginalJob} from '@/services/originalJobTracker'
import {cancelDeviceDownload, deviceDownloadJobs, forgetDeviceDownload} from '@/services/deviceDownloads'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import CompactPath from '@/components/elements/CompactPath.vue'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {useDialogsStore} from '@/stores/dialogs'
import {useItemsListSync} from '@/composable/itemsListSync'
import {chunkIds} from '@/utils/trashBatches'
import {getReadableFileSize} from '@/services/formatUtils'
import {originalOperationsApi as api, type OriginalSourceInfo, type OriginalSourceLookup, type OriginalDestination} from '@/services/typedApi/originalOperations'
import {ORIGINAL_BATCH_MAX_ITEMS, type OriginalJob, type OriginalOperation, type OriginalTarget} from '@shared/originalOperations'
const props = withDefaults(defineProps<{mediaIds: number[]; copyId?: string; initialKind?: OriginalOperation['kind']; scope?: OriginalTarget; scopeWritable?: boolean}>(), {scopeWritable: true})
const emit = defineEmits<{changed: []}>()
const visible = defineModel<boolean>({default: false})
const {t, te, locale} = useI18n()
const app = useAppStore()
const itemsStore = useItemsStore()
const dialogsStore = useDialogsStore()
const listSync = useItemsListSync()
const source = ref<OriginalSourceInfo>()
const sources = ref<OriginalSourceInfo[]>([])
const lookups = ref<OriginalSourceLookup[]>([])
/** Files picked instead of the cards' own ones, by card. */
const chosen = ref<Record<number, string>>({})
const choices = computed(() => copyChoices(lookups.value, chosen.value))
/** A browser saves one file at a time, so this is offered for a single card. */
const deviceCopyId = computed(() => {
  if (props.mediaIds.length !== 1 || !source.value) return undefined
  const copies = lookups.value[0]?.copies || []
  return (copies.find(copy => copy.id === chosen.value[props.mediaIds[0]]) || copies.find(copy => copy.primary))?.id
})
const jobs = ref<OriginalJob[]>([])
/** Files saved to this computer by the desktop app are not in the server journal. */
const deviceJobs = computed(() => deviceDownloadJobs(props.mediaIds))
const history = computed(() => [...jobs.value, ...deviceJobs.value].sort((a, b) => b.createdAt.localeCompare(a.createdAt)))
const isDeviceDownload = (id: string) => deviceJobs.value.some(job => job.id === id)
const kind = ref<OriginalOperation['kind']>('download')
const destination = ref('')
const newFolderName = ref('')
const conflict = ref<OriginalOperation['conflict']>('fail')
const confirmDelete = ref(false)
const removeSource = ref(false)
const targetConnection = ref('local')
const destinations = ref<OriginalDestination[]>([])
const destinationProvider = computed(() => kind.value === 'transfer' ? destinations.value.find(row => row.id === targetConnection.value)?.provider : source.value?.provider)
const destinationOptions = computed(() => destinations.value.map(row => ({value: row.id, title: row.name || t('originals.providers.' + row.provider), props: {disabled: !row.writable}})))
const transferModes = computed(() => [{value: false, title: t('originals.transfer_copy')}, {value: true, title: t('originals.transfer_remove')}])
const files = ref<File[]>([])
const destinationField = ref<{focus: () => void} | null>(null)
const folderBrowserOpen = ref(false)
const folderBrowse = ref<OriginalFolderBrowse>()
/** What the browser put into the field; no longer current once something else is typed. */
const picked = ref<{value: string; label?: string}>()
const pickedCurrent = computed(() => picked.value?.value === destination.value ? picked.value : undefined)
const pickedLabel = computed(() => pickedCurrent.value?.label)
/** Connection the destination belongs to; undefined for the file system of the server. */
const destinationConnection = computed(() => kind.value === 'download' ? undefined
  : kind.value === 'transfer' ? (targetConnection.value === 'local' ? undefined : targetConnection.value) : source.value?.source.connectionId)
const canBrowse = computed(() => kind.value === 'download' || (['transfer', 'move', 'mkdir', 'upload'].includes(kind.value)
  && (kind.value === 'transfer' || sameConnection.value) && ['local', 'nas', 'gdrive'].includes(destinationProvider.value || '')))
const pending = ref(false)
const error = ref('')
const sourceCopied = ref(false)
let sourceCopyTimer: ReturnType<typeof setTimeout> | undefined
async function copySourcePath() {
  if (!source.value?.path) return
  try {
    await navigator.clipboard.writeText(source.value.path)
    sourceCopied.value = true
    clearTimeout(sourceCopyTimer)
    sourceCopyTimer = setTimeout(() => { sourceCopied.value = false }, 1500)
  } catch { /* clipboard unavailable */ }
}
let generation = 0
let timer: ReturnType<typeof setTimeout> | undefined
const SAFE_KINDS: OriginalOperation['kind'][] = ['download', 'transfer', 'rename', 'mkdir', 'upload']
const DANGEROUS_KINDS: OriginalOperation['kind'][] = ['move', 'delete']
const kinds = computed(() => [...SAFE_KINDS, ...DANGEROUS_KINDS].filter(k => (props.mediaIds.length || ['mkdir', 'upload'].includes(k)) && (k !== 'rename' || props.mediaIds.length === 1)).map(value => ({value, title: t('originals.' + value)})))
const safeKinds = computed(() => kinds.value.filter(option => SAFE_KINDS.includes(option.value)))
const dangerousKinds = computed(() => kinds.value.filter(option => DANGEROUS_KINDS.includes(option.value)))
const actionIcons: Record<OriginalOperation['kind'], string> = {download: 'mdi-tray-arrow-down', transfer: 'mdi-swap-horizontal', rename: 'mdi-pencil-outline', mkdir: 'mdi-folder-plus-outline', upload: 'mdi-tray-arrow-up', move: 'mdi-folder-move-outline', delete: 'mdi-trash-can-outline'}
const stateColor = (state: string) => state === 'completed' ? 'success' : state === 'failed' ? 'error' : ['interrupted', 'awaiting_upload'].includes(state) ? 'warning' : 'primary'
const stateIcon = (state: string) => state === 'completed' ? 'mdi-check-circle-outline' : state === 'failed' ? 'mdi-alert-circle-outline' : state === 'running' ? 'mdi-progress-clock' : 'mdi-clock-outline'
const jobDate = (date: string) => new Date(date).toLocaleString(locale.value, {month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit'})
const conflicts = computed(() => ['fail', 'skip', 'keep-both'].map(value => ({value, title: t('originals.conflicts.' + value)})))
const sameConnection = computed(() => sources.value.every(row => row.source.connectionId === source.value?.source.connectionId))
const canSubmit = computed(() => !pending.value && (sources.value.filter(Boolean).length === props.mediaIds.length || !!props.scope) && !!source.value
  && (['download', 'transfer'].includes(kind.value) || sources.value.every(row => row.writable))
  && (['download', 'transfer', 'delete'].includes(kind.value) || sameConnection.value)
  && (kind.value !== 'transfer' || (destinations.value.some(row => row.id === targetConnection.value && row.writable) && (!removeSource.value || (confirmDelete.value && sources.value.every(row => row.writable)))))
  && (kind.value === 'delete' ? confirmDelete.value : !!destination.value.trim() || (destinationProvider.value === 'nas' && (['upload', 'transfer'].includes(kind.value) || (kind.value === 'move' && !!pickedCurrent.value))))
  && !(kind.value === 'mkdir' && destinationProvider.value !== 'gdrive' && !!pickedCurrent.value)
  && (kind.value !== 'upload' || files.value.length > 0)
  && (kind.value !== 'mkdir' || source.value?.provider !== 'gdrive' || !!newFolderName.value.trim()))
const errorText = (code?: string) => code && te('originals.errors.' + code) ? t('originals.errors.' + code) : t('originals.errors.operation_failed')
function basename(key: string) { return key.split(/[/\\]/).pop() || key }
/** Sources of all files, a few hundred per request; null when the dialog moved on meanwhile. */
async function lookupSources(current: number) {
  const rows: OriginalSourceLookup[] = []
  for (const ids of chunkIds(props.mediaIds, ORIGINAL_BATCH_MAX_ITEMS)) {
    const picked = Object.fromEntries(ids.filter(id => chosen.value[id]).map(id => [id, chosen.value[id]]))
    const {data} = await api.sources(ids, picked)
    if (current !== generation) return null
    rows.push(...data.items)
  }
  return rows
}
let lookupRun = 0
/** False when the dialog or a newer lookup moved on: a late answer must not bring back a previously chosen file. */
async function refreshSources(current: number): Promise<boolean> {
  const run = ++lookupRun
  let rows = await lookupSources(current)
  if (!rows || run !== lookupRun) return false
  const valid = validChoices(rows, chosen.value)
  if (Object.keys(valid).length !== Object.keys(chosen.value).length) {
    chosen.value = valid
    rows = await lookupSources(current)
    if (!rows || run !== lookupRun) return false
  }
  lookups.value = rows
  return true
}
function applySources() {
  const infos = new Map(lookups.value.map(row => [row.mediaId, row.info]))
  const failed = lookups.value.find(row => !row.info)
  if (failed) { sources.value = []; source.value = undefined; error.value = errorText(failed.error); return }
  sources.value = props.mediaIds.map(id => infos.get(id)!); source.value = sources.value[0]
}
async function chooseCopy(mediaId: number, copyId: string) {
  if (pending.value) return
  chosen.value = {...chosen.value, [mediaId]: copyId}
  // A confirmation was given for the previous file.
  confirmDelete.value = false; removeSource.value = false
  await action(async current => {
    // Until the new file is known, nothing may be submitted for the old one.
    sources.value = []; source.value = undefined
    if (!await refreshSources(current)) return
    applySources()
    // The folder for a copy on the server or another source does not depend on the chosen file.
    if (source.value && !['download', 'transfer'].includes(kind.value)) destination.value = defaultDestination()
  })
}
const downloadToDevice = () => action(async () => { await downloadMediaCopy(props.mediaIds[0], deviceCopyId.value!) })
async function loadJobs(current: number) {
  const {data} = await api.jobs()
  if (current !== generation) return
  const previous = new Map(jobs.value.map(job => [job.id, job.state]))
  const indexById = new Map(props.mediaIds.map((id, index) => [id, index]))
  jobs.value = data.filter(job => job.items.some(item => item.mediaId && indexById.has(item.mediaId))
    || job.items.some(item => !item.mediaId && item.target?.connectionId === (props.scope?.connectionId || source.value?.source.connectionId))).reverse()
  if (jobs.value.some(job => previous.has(job.id) && previous.get(job.id) !== job.state && (job.state === 'completed' || job.state === 'failed'))) {
    if (!await refreshSources(current)) { schedulePoll(current); return }
    for (const {mediaId: id, info} of lookups.value) {
      // A file that was just deleted has no source any more.
      if (!info) continue
      const index = indexById.get(id) ?? -1
      // A finished operation can put another file in place of the confirmed one, e.g. the card's own file after its copy is gone.
      if (index >= 0 && sources.value[index]?.path !== info.path) confirmDelete.value = false
      if (index >= 0) sources.value[index] = info
      source.value = sources.value[0]
      // Operations with another copy leave the card on its own file.
      if (info.copyId) continue
      const patch = {path: info.path, basename: info.name, ext: info.ext || ''}
      itemsStore.updateItem({id, item: patch})
      if (dialogsStore.mediaEditing.media?.id === id) dialogsStore.mediaEditing.media = {...dialogsStore.mediaEditing.media, ...patch}
    }
    listSync.getItemsFromDb({ids: props.mediaIds, type: 'media'})
    emit('changed')
  }
  schedulePoll(current)
}
function schedulePoll(current: number) {
  clearTimeout(timer)
  if (visible.value && current === generation) timer = setTimeout(() => {
    void loadJobs(current).catch(() => { if (current === generation) { error.value = errorText(); schedulePoll(current) } })
  }, 1000)
}
async function action(run: (current: number) => Promise<void>) {
  const current = generation; pending.value = true; error.value = ''
  try { await run(current) } catch (err) { if (current === generation) error.value = errorText((err as {response?: {data?: {code?: string}}}).response?.data?.code) }
  finally { if (current === generation) pending.value = false }
}
const openFolderBrowser = () => action(async current => {
  const connectionId = destinationConnection.value
  // A new folder's path ends with its name, so browsing starts next to it.
  const value = destination.value.trim()
  const typed = kind.value === 'mkdir' && connectionId !== 'google-drive' && value !== props.scope?.key ? parent(value) : value
  // Moving usually stays close to the file.
  const folder = typed || (kind.value === 'move' && connectionId !== 'google-drive' && source.value ? parent(source.value.source.key) : '')
  let next: OriginalFolderBrowse
  if (!connectionId) next = browseLocalFolder(folder)
  else if (connectionId === 'google-drive') next = browseDriveFolder(folder, t('originals.providers.gdrive'))
  else {
    const {data} = await apiClient.get<NasConnection[]>('/api/nas/connections')
    if (current !== generation) return
    const connection = data.find(row => row.id === connectionId)
    if (!connection) { error.value = errorText(); return }
    next = browseNasFolder(connection, folder)
  }
  folderBrowse.value = next
  folderBrowserOpen.value = true
})
function onFolderPicked([path]: string[]) {
  const browse = folderBrowse.value
  if (!browse || !path) return
  let folder: string
  // The path can be typed in the browser too, also one outside of the source.
  try { folder = browse.toDestination(path) } catch { error.value = errorText('invalid_path'); return }
  const naming = kind.value === 'mkdir' && destinationProvider.value !== 'gdrive'
  destination.value = naming ? join(folder, '') : folder
  picked.value = {value: destination.value, label: browse.describe?.(path)}
  // The name of the new folder is still to be typed after the chosen one.
  if (naming) void nextTick(() => destinationField.value?.focus())
}
async function submit() {
  if (!canSubmit.value) return
  await action(async current => {
    const items: OriginalOperation[] = []
    const connectionId = kind.value === 'transfer' ? (targetConnection.value === 'local' ? undefined : targetConnection.value) : kind.value === 'download' ? undefined : source.value!.source.connectionId
    const drive = connectionId === 'google-drive'
    if (kind.value === 'upload') {
      for (const file of files.value) items.push({kind: 'upload', conflict: conflict.value, target: {connectionId, key: drive ? destination.value.trim() : join(destination.value.trim(), file.name), ...(drive ? {name: file.name} : {})}, uploadSize: file.size})
    } else if (kind.value === 'mkdir') items.push({kind: 'mkdir', conflict: conflict.value, target: {connectionId, key: destination.value.trim(), ...(drive ? {name: newFolderName.value.trim()} : {})}})
    else for (let i = 0; i < props.mediaIds.length; i++) {
      const row = sources.value[i]
      const target = kind.value === 'delete' ? undefined : {connectionId: kind.value === 'transfer' ? connectionId : kind.value === 'download' ? undefined : row.source.connectionId,
        key: drive ? (kind.value === 'rename' ? row.parentKey || 'root' : destination.value.trim()) : kind.value === 'rename' ? join(parent(row.source.key), destination.value.trim()) : join(destination.value.trim(), row.name || basename(row.source.key)),
        ...(drive ? {name: kind.value === 'rename' ? destination.value.trim() : row.name} : {})}
      items.push({kind: kind.value, mediaId: props.mediaIds[i], ...(row.copyId ? {copyId: row.copyId} : {}), target, conflict: conflict.value, ...(kind.value === 'delete' ? {confirmDelete: true as const} : {}), ...(kind.value === 'transfer' ? {removeSource: removeSource.value, ...(removeSource.value ? {confirmDelete: true as const} : {})} : {})})
    }
    // One server job is limited in size; the files do not depend on each other, so one bad file must not hold back the rest.
    const created: OriginalJob[] = []
    for (const batch of chunkIds(items, ORIGINAL_BATCH_MAX_ITEMS)) {
      const {data} = await api.create(batch, batch.length > 1 && kind.value !== 'upload' ? {continueOnError: true} : {})
      trackOriginalJob(data)
      if (current !== generation) return
      created.push(data)
      jobs.value = [data, ...jobs.value]
    }
    await loadJobs(current)
    if (kind.value === 'upload') {
      const targets = created.flatMap(job => job.items.map(item => ({jobId: job.id, itemId: item.id})))
      for (let i = 0; i < files.value.length; i++) { if (current !== generation) return; await api.upload(targets[i].jobId, targets[i].itemId, files.value[i]) }
    }
    confirmDelete.value = false
    await loadJobs(current)
  })
}
const retry = (id: string) => action(async current => {
  const download = deviceJobs.value.find(job => job.id === id)?.items[0]
  if (download) {
    if (await downloadMediaCopy(download.mediaId!, download.copyId!)) forgetDeviceDownload(id)
    return
  }
  const {data} = await api.retry(id, conflict.value)
  trackOriginalJob(data)
  if (current !== generation) return
  jobs.value = jobs.value.map(job => job.id === id ? data : job)
  await loadJobs(current)
})
const cancel = (id: string) => action(async current => {
  if (isDeviceDownload(id)) { await cancelDeviceDownload(id); return }
  await api.cancel(id); await loadJobs(current)
})
const resumeUpload = (job: OriginalJob, id: string, selection: File | File[] | null) => action(async current => {
  const file = Array.isArray(selection) ? selection[0] : selection
  if (!file) return
  const item = job.items.find(row => row.id === id)!
  if (file.size !== item.uploadSize || file.name !== (item.target!.name || basename(item.target!.key))) { error.value = t('originals.errors.wrong_upload'); return }
  trackOriginalJob(job)
  await api.upload(job.id, id, file); await loadJobs(current)
})
watch([kind, targetConnection, chosen], () => { picked.value = undefined; folderBrowserOpen.value = false })
watch(removeSource, () => { confirmDelete.value = false })
watch(targetConnection, () => { if (kind.value === 'transfer') destination.value = targetConnection.value === 'google-drive' ? 'root' : '' })
const defaultDestination = () => kind.value === 'transfer' ? (targetConnection.value === 'google-drive' ? 'root' : '') : kind.value === 'rename' ? source.value?.name || basename(source.value?.source.key || '') : source.value?.provider === 'gdrive' && kind.value !== 'download' ? source.value.parentKey || 'root' : props.scope?.key || ''
watch(kind, () => {
  confirmDelete.value = false
  destination.value = defaultDestination()
  if (kind.value === 'transfer') {
    const current = generation
    void api.destinations().then(({data}) => { if (current === generation) destinations.value = data })
      .catch(() => { if (current === generation) error.value = errorText() })
  }
})

watch([visible, () => props.mediaIds.join(','), () => props.copyId, () => props.initialKind, () => JSON.stringify(props.scope), () => app.dbPath, () => app.localhost], async () => {
  const current = ++generation; clearTimeout(timer)
  folderBrowserOpen.value = false; folderBrowse.value = undefined; picked.value = undefined; sourceCopied.value = false
  source.value = undefined; sources.value = []; lookups.value = []; jobs.value = []; destinations.value = []; targetConnection.value = 'local'; removeSource.value = false; kind.value = 'download'; error.value = ''; pending.value = false; confirmDelete.value = false
  chosen.value = props.copyId && props.mediaIds.length === 1 ? {[props.mediaIds[0]]: props.copyId} : {}
  if (!visible.value) return
  try {
    await loadJobs(current)
    if (!await refreshSources(current)) return
    if (props.mediaIds.length) applySources()
    if (error.value) {
      // Another copy can still be picked: keep the action the dialog was opened for.
      if (props.initialKind && kinds.value.some(option => option.value === props.initialKind)) kind.value = props.initialKind
      return
    }
    if (!props.mediaIds.length && props.scope) {
      source.value = {provider: props.scope.connectionId === 'google-drive' ? 'gdrive' : props.scope.connectionId ? 'nas' : 'local', source: props.scope,
        name: '', path: props.scope.key, parentKey: props.scope.key, writable: props.scopeWritable !== false}
      sources.value = [source.value]
      kind.value = 'mkdir'; destination.value = props.scope.key
    } else if (props.initialKind && kinds.value.some(option => option.value === props.initialKind)) {
      kind.value = props.initialKind
      destination.value = defaultDestination()
    }
    await loadJobs(current)
  } catch { if (current === generation) error.value = errorText() }
}, {immediate: true})
onBeforeUnmount(() => { generation++; clearTimeout(timer); clearTimeout(sourceCopyTimer) })
</script>

<style scoped lang="scss" src="@/assets/styles/operation-dialog.scss"></style>
<style scoped lang="scss">
.originals-layout { display: grid; grid-template-columns: minmax(0, 1.1fr) minmax(0, 1fr); gap: 16px; }
.originals-form { min-width: 0; }
.originals-source {
  display: flex; align-items: center; gap: 10px; padding: 8px 10px; margin-bottom: 10px;
  border: 1px solid var(--operation-border); border-radius: 10px; background: rgba(var(--v-theme-primary), .03);
  &__icon {
    display: grid; place-items: center; flex-shrink: 0;
    width: 32px; height: 32px; border-radius: 9px;
    color: rgb(var(--v-theme-primary)); background: rgba(var(--v-theme-primary), .1);
  }
  &__text { display: flex; flex-direction: column; gap: 2px; min-width: 0; flex: 1; }
  &__title-row { display: flex; align-items: center; flex-wrap: wrap; gap: 4px 8px; }
  strong { font-size: .75rem; font-weight: 600; overflow-wrap: anywhere; }
  &__provider {
    padding: 0 6px; border-radius: 999px;
    background: rgba(var(--v-theme-on-surface), .06); color: var(--operation-muted);
    font-size: .625rem; font-weight: 500; line-height: 1.7;
  }
  &__readonly {
    display: inline-flex; align-items: center; gap: 3px;
    padding: 0 6px; border-radius: 999px;
    background: rgba(var(--v-theme-warning), .14); color: rgb(var(--v-theme-warning));
    font-size: .625rem; font-weight: 500; line-height: 1.7;
  }
  &__path { font-size: .6875rem; color: var(--operation-muted); }
  &__copy { flex-shrink: 0; color: var(--operation-muted); }
}
.originals-action-group { margin-bottom: 10px; }
.originals-action-group__label {
  margin-bottom: 6px; font-size: .6875rem; font-weight: 600; letter-spacing: .01em;
  color: var(--operation-muted); text-transform: uppercase;
}
.originals-action-group--danger .originals-action-group__label { color: rgba(var(--v-theme-error), .85); }
.originals-actions { display: flex; flex-wrap: wrap; gap: 4px; }
.originals-action {
  height: 32px !important; padding: 0 14px !important; min-width: 0; border-color: var(--operation-border); border-radius: 999px;
  font-size: .75rem;
  // global app.scss forces .v-btn__content to display:block, so flex gap doesn't work — space via Vuetify's prepend slot
  :deep(.v-btn__prepend) { margin-inline: 0 8px !important; }
  :deep(.v-btn__content) { line-height: 1.2; }
  &--selected { font-weight: 600; box-shadow: 0 2px 6px rgba(var(--v-theme-primary), .2); }
  &--danger:not(.originals-action--selected) { border-color: rgba(var(--v-theme-error), .28); }
  &--selected.originals-action--danger { box-shadow: 0 2px 6px rgba(var(--v-theme-error), .2); }
}
.originals-settings { display: flex; flex-direction: column; gap: 10px; }
.originals-submit-bar {
  position: sticky;
  bottom: -4px;
  z-index: 2;
  display: flex; flex-wrap: wrap; gap: 8px;
  margin: 4px -4px -4px;
  padding: 10px 4px 4px;
  background: linear-gradient(180deg, rgba(var(--v-theme-surface), 0), rgb(var(--v-theme-surface)) 28%);
}
.originals-submit { align-self: flex-start; }
.originals-history { padding-left: 16px; border-left: 1px solid var(--operation-border); min-width: 0; }
.originals-history__hint { margin: 0 0 8px; font-size: .6875rem; color: var(--operation-muted); line-height: 1.5; }
.originals-job {
  padding: 8px 10px; margin-bottom: 6px; border: 1px solid var(--operation-border); border-radius: 10px;
  &__heading { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: 4px; }
  &__heading time { color: var(--operation-muted); font-size: .625rem; }
  &__heading :deep(.v-chip) { max-width: 100%; height: auto; min-height: 22px; padding-block: 2px; font-size: .6875rem; }
  &__heading :deep(.v-chip__content) { white-space: normal; }
  &__item { padding-block: 8px; }
  &__item + &__item { border-top: 1px solid var(--operation-border); }
  &__name { display: flex; align-items: center; gap: 5px; font-size: .75rem; }
  &__name strong { font-weight: 500; }
  &__path { margin-top: 2px; font-size: .6875rem; color: var(--operation-muted); overflow-wrap: anywhere; }
  &__progress { display: flex; justify-content: space-between; gap: 6px; color: var(--operation-muted); font-size: .625rem; }
  &__error { display: flex; align-items: flex-start; gap: 4px; margin-top: 5px; font-size: .6875rem; line-height: 1.5; }
  &__error .v-icon { margin-top: 2px; }
}
@media (max-width: 700px) {
  .originals-layout { grid-template-columns: minmax(0, 1fr); gap: 12px; }
  .originals-history { padding: 10px 0 0; border-left: 0; border-top: 1px solid var(--operation-border); }
}

// Local workspace layout: keep these overrides within the originals dialog.
.originals-workspace {
  @media (max-width: 600px) {
    :deep(.originals-header .content) {
      min-height: 40px !important;
      padding: 4px 16px !important;
    }
    :deep(.originals-header .headline__title) { font-size: .875rem !important; line-height: 1.3; }
    :deep(.originals-header .dialog-header__close) { width: 28px; height: 28px; min-height: 28px; }
  }
  .operation-body { padding: 16px 20px 20px !important; }
  .operation-hero { padding: 0; margin-bottom: 16px; border: 0; background: transparent; gap: 16px; align-items: flex-start; }
  .operation-hero p { font-size: .75rem; line-height: 1.5; max-width: 70ch; }
  .originals-layout { grid-template-columns: minmax(0, 1.35fr) minmax(0, 1fr); gap: 20px; align-items: start; }
  .originals-source { padding: 12px; margin-bottom: 16px; border-radius: 12px; }
  .originals-source strong { font-size: .8125rem; }
  .originals-source__text { gap: 4px; }
  .originals-action-picker { margin-bottom: 0; }
  .operation-section-heading { margin-bottom: 10px; }
  .operation-section-heading h3 { font-size: .75rem; font-weight: 600; }
  .originals-settings { position: relative; padding: 16px; gap: 14px; border: 1px solid var(--operation-border); border-radius: 12px; background: rgba(var(--v-theme-on-surface), .02); }
  .originals-submit-bar {
    background: linear-gradient(180deg, rgba(var(--v-theme-on-surface), 0), rgba(var(--v-theme-on-surface), .02) 28%, rgba(var(--v-theme-on-surface), .02));
  }
  .originals-settings__heading { display: flex; align-items: center; gap: 8px; }
  .originals-settings__heading h3 { font-size: .8125rem; font-weight: 600; }
  .originals-settings :deep(.v-alert__content) { font-size: .75rem; line-height: 1.5; }
  .originals-submit { min-height: 34px; padding-inline: 14px; }
  .originals-history { padding: 14px; border: 1px solid var(--operation-border); border-radius: 12px; background: rgba(var(--v-theme-on-surface), .015); }
  .originals-history__hint { margin-bottom: 12px; }
  .operation-empty { min-height: 160px; padding: 20px 8px; }
  .operation-empty p { max-width: 28ch; }
  .operation-footer { padding: 9px 20px; }
}
.originals-workspace .originals-settings--delete {
  gap: 8px;
  padding: 12px;

  .originals-delete-source {
    margin-top: 4px;
    font-size: .6875rem;
    overflow-wrap: anywhere;
  }
  .v-checkbox :deep(.v-label) {
    font-size: .75rem;
    line-height: 1.4;
  }
  .originals-submit { min-height: 28px; padding-inline: 10px; }
}
@media (max-width: 700px) {
  .originals-workspace {
    .operation-body { padding: 12px !important; }
    .originals-layout { grid-template-columns: minmax(0, 1fr); gap: 16px; }
    .originals-history { padding: 12px; }
    .originals-settings { padding: 12px; }
    .operation-footer { padding-inline: 12px; }
  }
}
</style>
