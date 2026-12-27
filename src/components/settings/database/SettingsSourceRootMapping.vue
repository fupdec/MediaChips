<template>
  <section class="source-mapping" :class="{'source-mapping--minimal': minimal}" data-testid="source-root-mapping">
    <p v-if="!minimal" class="text-body-2 text-medium-emphasis">{{ t('sourceMapping.hint') }}</p>
    <Teleport :to="suggestionToolsTarget || suggestionsTarget || 'body'" :disabled="!suggestionToolsTarget && !suggestionsTarget">
    <div class="source-mapping__toolbar" :class="{'source-mapping__toolbar--minimal': minimal}">
      <p v-if="!minimal" class="source-mapping__toolbar-hint">{{ t('sourceMapping.suggestion_hint') }}</p>
      <div class="source-mapping__toolbar-actions">
        <span v-if="minimal" v-tooltip:top="t('sourceMapping.refresh_suggestions')" class="source-mapping__icon-action">
          <v-btn icon="mdi-magnify" size="small" variant="text" rounded="lg"
            :aria-label="t('sourceMapping.refresh_suggestions')"
            :loading="pending && action === 'refresh'" :disabled="pending" @click="refreshSuggestions" />
        </span>
        <v-btn v-else size="small" variant="tonal" rounded="lg" prepend-icon="mdi-magnify"
          :loading="pending && action === 'refresh'" :disabled="pending" @click="refreshSuggestions">
          {{ t('sourceMapping.refresh_suggestions') }}
        </v-btn>
        <template v-if="pending && action === 'refresh'">
          <v-btn v-if="minimal" size="small" variant="tonal" color="error" rounded="lg" icon="mdi-stop"
            :aria-label="t('common.stop')" :title="t('common.stop')"
            data-testid="source-root-mapping-stop" @click="stop" />
          <v-btn v-else size="small" variant="tonal" color="error" rounded="lg" prepend-icon="mdi-stop"
            data-testid="source-root-mapping-stop" @click="stop">
            {{ t('common.stop') }}
          </v-btn>
        </template>
      </div>
    </div>
    </Teleport>

    <Teleport :to="suggestionsTarget || 'body'" :disabled="!suggestionsTarget">
    <div v-if="suggestions.length" class="source-mapping__suggestions">
      <article v-for="suggestion in suggestions" :key="suggestion.id" class="source-mapping__suggestion" :class="{'source-mapping__suggestion--minimal': minimal}">
        <div class="source-mapping__pair">
          <div class="source-mapping__pair-side">
            <v-icon size="18" aria-hidden="true">{{ aliasIcon(suggestion.left) }}</v-icon>
            <span :title="aliasPath(suggestion.left)">{{ aliasPath(suggestion.left) }}</span>
          </div>
          <v-icon class="source-mapping__pair-link" size="18" aria-hidden="true">mdi-link-variant</v-icon>
          <div class="source-mapping__pair-side">
            <v-icon size="18" aria-hidden="true">{{ aliasIcon(suggestion.right) }}</v-icon>
            <span :title="aliasPath(suggestion.right)">{{ aliasPath(suggestion.right) }}</span>
          </div>
        </div>
        <SettingsInfoHint v-if="minimal" v-slot="{props: tooltipProps}"
          :text="[t('sourceMapping.suggestion_match', {count: suggestion.matchCount, overlap: Math.round(suggestion.overlap * 100)}), t('sourceMapping.suggestion_hint')]">
          <p v-bind="tooltipProps" class="source-mapping__match source-mapping__match--minimal" tabindex="0"
            :aria-label="t('sourceMapping.suggestion_match', {count: suggestion.matchCount, overlap: Math.round(suggestion.overlap * 100)})">
            <v-icon size="15" aria-hidden="true">mdi-file-multiple-outline</v-icon>
            <span>{{ suggestion.matchCount }}</span>
            <strong>{{ Math.round(suggestion.overlap * 100) }}%</strong>
          </p>
        </SettingsInfoHint>
        <p v-else class="source-mapping__match">{{ t('sourceMapping.suggestion_match', {count: suggestion.matchCount, overlap: Math.round(suggestion.overlap * 100)}) }}</p>
        <div class="source-mapping__suggestion-actions">
          <v-btn size="small" variant="flat" color="primary" rounded="lg" :disabled="pending" @click="review(suggestion)">{{ t('sourceMapping.suggestion_review') }}</v-btn>
          <span v-if="minimal" v-tooltip:top="t('sourceMapping.suggestion_dismiss')" class="source-mapping__icon-action">
            <v-btn icon="mdi-close" size="small" variant="text" rounded="lg" :disabled="pending"
              :aria-label="t('sourceMapping.suggestion_dismiss')" @click="dismiss(suggestion.id)" />
          </span>
          <v-btn v-else size="small" variant="text" rounded="lg" :disabled="pending" @click="dismiss(suggestion.id)">{{ t('sourceMapping.suggestion_dismiss') }}</v-btn>
        </div>
      </article>
    </div>

    </Teleport>

    <v-alert v-if="!connections.length" type="info" variant="tonal" density="compact" class="source-mapping__alert">
      {{ t('sourceMapping.no_connections') }}
    </v-alert>

    <div class="source-mapping__sides">
      <div class="source-mapping__side">
        <div class="source-mapping__side-head">
          <span class="source-mapping__side-icon"><v-icon size="18">mdi-folder-outline</v-icon></span>
          <div :class="{'source-mapping__side-title': minimal}">
            <strong>{{ t('sourceMapping.local_side') }}</strong>
            <SettingsInfoHint v-if="minimal" :text="t('sourceMapping.local_root_hint')" />
            <p v-else>{{ t('sourceMapping.local_root_hint') }}</p>
          </div>
        </div>
        <v-text-field :model-value="localRoot" @update:model-value="localRoot = $event ?? ''" :label="t('sourceMapping.local_root')" :placeholder="t('sourceMapping.local_placeholder')"
          variant="outlined" density="compact" rounded="lg" hide-details clearable :disabled="pending"
          @keyup.enter="canPreview && preview()">
          <template #append-inner>
            <v-btn icon="mdi-folder-open-outline" size="x-small" variant="text" :disabled="pending"
              :aria-label="t('settings_labels.database.select_folder')" :title="t('settings_labels.database.select_folder')"
              @click="openLocalBrowser" />
          </template>
        </v-text-field>
        <div v-if="volumes.length" class="source-mapping__volumes">
          <span v-if="minimal" v-tooltip:top="t('sourceMapping.volumes')" class="source-mapping__volumes-icon" tabindex="0" role="img" :aria-label="t('sourceMapping.volumes')">
            <v-icon size="18" aria-hidden="true">mdi-harddisk</v-icon>
          </span>
          <span v-else>{{ t('sourceMapping.volumes') }}</span>
          <v-chip v-for="volume in volumes" :key="volume.rootKey" size="small" variant="tonal" rounded="lg"
            :disabled="pending" :title="volume.rootKey" @click="localRoot = volume.rootKey">
            {{ volume.label }}
          </v-chip>
        </div>
      </div>

      <div class="source-mapping__join" aria-hidden="true">
        <v-icon size="22">mdi-link-variant</v-icon>
      </div>

      <div class="source-mapping__side">
        <div class="source-mapping__side-head">
          <span class="source-mapping__side-icon"><v-icon size="18">mdi-nas</v-icon></span>
          <div :class="{'source-mapping__side-title': minimal}">
            <strong>{{ t('sourceMapping.remote_side') }}</strong>
            <SettingsInfoHint v-if="minimal" :text="t('sourceMapping.remote_root_hint')" />
            <p v-else>{{ t('sourceMapping.remote_root_hint') }}</p>
          </div>
        </div>
        <v-select v-model="connectionId" :items="connectionItems" item-title="title" item-value="value"
          :label="t('sourceMapping.connection')" variant="outlined" density="compact" rounded="lg" hide-details
          :disabled="pending || !connections.length">
          <template #selection="{item}">
            <span class="source-mapping__connection">
              <v-icon size="16" aria-hidden="true">{{ item.raw.icon }}</v-icon>
              <span>{{ item.raw.title }}</span>
              <small>{{ item.raw.subtitle }}</small>
            </span>
          </template>
          <template #item="{item, props: itemProps}">
            <v-list-item v-bind="itemProps" :prepend-icon="item.raw.icon" :subtitle="item.raw.subtitle" />
          </template>
        </v-select>
        <v-text-field :model-value="remoteRoot" @update:model-value="remoteRoot = $event ?? ''" :label="t('sourceMapping.remote_root')" :placeholder="t('sourceMapping.remote_root_placeholder')"
          variant="outlined" density="compact" rounded="lg" hide-details clearable :disabled="pending || !connectionId"
          @keyup.enter="canPreview && preview()">
          <template #append-inner>
            <v-btn icon="mdi-folder-open-outline" size="x-small" variant="text" :disabled="pending || !selectedConnection"
              :aria-label="t('settings_labels.database.select_folder')" :title="t('settings_labels.database.select_folder')"
              @click="openRemoteBrowser" />
          </template>
        </v-text-field>
        <p v-if="remoteRootLabel" class="source-mapping__picked">{{ t('sourceMapping.picked_folder', {name: remoteRootLabel}) }}</p>
      </div>
    </div>

    <div class="source-mapping__controls" :class="{'source-mapping__controls--minimal': minimal}">
    <div class="source-mapping__sample-row">
    <v-switch v-model="sample" color="primary" hide-details inset :disabled="pending"
      class="settings-switch settings-switch--with-description source-mapping__sample"
      data-testid="source-mapping-sample">
      <template #label>
        <span class="d-flex flex-column ml-4">
          <span class="text-body-1 text-high-emphasis">{{ t('sourceMapping.sample') }}</span>
          <span v-if="!minimal" class="text-caption text-medium-emphasis mt-1">{{ t('sourceMapping.sample_hint') }}</span>
        </span>
      </template>
    </v-switch>
    <SettingsInfoHint v-if="minimal" :text="t('sourceMapping.sample_hint')" />
    </div>

    <div class="source-mapping__actions">
      <v-btn v-tooltip:top="minimal ? t('sourceMapping.preview') : ''" variant="tonal" rounded="lg" prepend-icon="mdi-file-compare"
        :aria-label="minimal ? t('sourceMapping.preview') : undefined"
        :loading="pending && action === 'preview'" :disabled="pending || !canPreview" @click="preview">
        {{ minimal ? t('common.preview') : t('sourceMapping.preview') }}
      </v-btn>
      <v-btn variant="flat" color="primary" rounded="lg" prepend-icon="mdi-link-variant"
        :loading="pending && action === 'confirm'" :disabled="pending || !canConfirm" @click="confirm">
        {{ t('sourceMapping.confirm') }}
      </v-btn>
      <v-btn v-if="pending && (action === 'preview' || action === 'confirm')" variant="tonal" color="error" rounded="lg"
        prepend-icon="mdi-stop" data-testid="source-root-mapping-stop" @click="stop">
        {{ t('common.stop') }}
      </v-btn>
    </div>
    </div>

    <Teleport :to="suggestionsTarget || 'body'" :disabled="!suggestionsTarget || !suggestionError">
    <v-alert v-if="error" type="error" variant="tonal" density="compact" class="source-mapping__alert" role="alert">{{ error }}</v-alert>

    </Teleport>
    <div v-if="report" class="source-mapping__report" data-testid="source-root-mapping-report">
      <div class="source-mapping__stats">
        <template v-for="stat in reportStats" :key="stat.key">
          <SettingsInfoHint v-if="minimal && (stat.key === 'linked' || stat.value)" v-slot="{props: tooltipProps}" :text="t('sourceMapping.stats.' + stat.key)">
            <div v-bind="tooltipProps" tabindex="0" class="source-mapping__stat source-mapping__stat--minimal" :class="{'source-mapping__stat--alert': stat.alert && stat.value}">
              <v-icon size="18" aria-hidden="true">{{ reportIcons[stat.key] }}</v-icon>
              <strong>{{ stat.value }}</strong>
              <span class="source-mapping__sr">{{ t('sourceMapping.stats.' + stat.key) }}</span>
            </div>
          </SettingsInfoHint>
          <div v-else-if="!minimal" class="source-mapping__stat" :class="{'source-mapping__stat--alert': stat.alert && stat.value}">
            <strong>{{ stat.value }}</strong>
            <span>{{ t('sourceMapping.stats.' + stat.key) }}</span>
          </div>
        </template>
      </div>
      <p v-if="!canConfirm && report" class="source-mapping__stale">{{ t('sourceMapping.preview_stale') }}</p>
      <details v-if="problemItems.length" class="source-mapping__problems">
        <summary>{{ t('sourceMapping.report_items', {count: problemItems.length}) }}</summary>
        <ul>
          <li v-for="item in problemItems" :key="item.mediaId + ':' + item.relativePath">
            <span class="source-mapping__status" :class="'source-mapping__status--' + item.status">{{ t('sourceMapping.status.' + item.status) }}</span>
            <span class="source-mapping__path" :title="item.fromPath + ' → ' + item.toPath">{{ item.relativePath }}</span>
          </li>
        </ul>
        <p v-if="report.truncated" class="text-caption">{{ t('sourceMapping.report_truncated', {count: report.items.length}) }}</p>
      </details>
    </div>

    <div v-if="sources.length" class="source-mapping__mapped">
      <h4>{{ t('sourceMapping.mapped_title') }}</h4>
      <article v-for="source in sources" :key="source.id" class="source-mapping__source">
        <div class="source-mapping__source-head">
          <strong>{{ source.name }}</strong>
          <div class="source-mapping__aliases">
            <span v-for="alias in source.aliases" :key="alias.id" class="source-mapping__alias" :title="aliasPath(alias)">
              <v-icon size="14" aria-hidden="true">{{ aliasIcon(alias) }}</v-icon>
              {{ aliasPath(alias) }}
            </span>
          </div>
        </div>
        <v-select :model-value="source.preferredAliasId" :items="aliasItems(source)" item-title="title" item-value="value"
          :label="t('sourceMapping.preference')" variant="outlined" density="compact" rounded="lg" hide-details
          :disabled="pending" @update:model-value="value => setPreference(source.id, value)" />
      </article>
    </div>

    <DialogBrowseFolder v-if="browserOpen" v-model="browserOpen" :initial-path="browserPath"
      :directory-loader="browserLoader" :path-titles="browserTitles" @confirm="applyBrowsedFolder" />
  </section>
</template>

<script setup lang="ts">
import {computed, onBeforeUnmount, onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {apiClient} from '@/services/apiClient'
import DialogBrowseFolder from '@/components/dialogs/DialogBrowseFolder.vue'
import SettingsInfoHint from '@/components/settings/SettingsInfoHint.vue'
import {listCloudFolders} from '@/services/cloudFolderBrowse'
import {listNasDirectory, nasBrowserPath, nasRelativePath} from '@/services/nasBrowse'
import type {BrowseDirectoryLoader} from '@/services/typedApi/browse'
import type {SourceRootLinkItem, SourceRootLinkReport, SourceRootSuggestion, StorageAliasInput, StorageSource} from '@shared/sourceRootMapping'
import type {NasConnection} from '@shared/nas'
import type {CloudAccount} from '@shared/cloudAccounts'

const props = defineProps<{suggestionsTarget?: HTMLElement; suggestionToolsTarget?: HTMLElement; minimal?: boolean}>()
const emit = defineEmits<{mappingChanged: []; review: []; suggestionsChanged: [count: number, reveal?: boolean]}>()
defineExpose({reload: () => load().catch(() => {})})

type ConnectionOption = {
  id: string
  name: string
  kind: StorageAliasInput['kind']
  subtitle: string
  icon: string
  nas?: NasConnection
  cloud?: CloudAccount
}

const {t} = useI18n()
const localRoot = ref('')
const remoteRoot = ref('')
const connectionId = ref('')
const sample = ref(false)
const pending = ref(false)
const action = ref<'refresh' | 'preview' | 'confirm' | 'dismiss' | ''>('')
const error = ref('')
const suggestionError = ref(false)
const report = ref<SourceRootLinkReport | null>(null)
const previewKey = ref('')
const sources = ref<StorageSource[]>([])
const suggestions = ref<SourceRootSuggestion[]>([])
const suggestionId = ref('')
const connections = ref<ConnectionOption[]>([])
const volumes = ref<Array<{rootKey: string; label: string}>>([])
const browserOpen = ref(false)
const browserPath = ref('')
const browserLoader = ref<BrowseDirectoryLoader>()
const browserTitles = ref<Record<string, string>>({})
let pathFromBrowser = (path: string) => path
let remoteLabelFromBrowser = (_path: string) => ''
const remoteRootLabel = ref('')
let abort: AbortController | null = null
const requestConfig = (signal: AbortSignal) => ({signal, timeout: 0})
const stopped = (signal: AbortSignal) => signal.aborted

const connectionItems = computed(() => connections.value.map(connection => ({
  title: connection.name, value: connection.id, subtitle: connection.subtitle, icon: connection.icon, raw: connection,
})))
const selectedConnection = computed(() => connections.value.find(connection => connection.id === connectionId.value))
const canPreview = computed(() => Boolean(localRoot.value.trim() && connectionId.value))
const payload = () => ({
  left: {kind: 'local' as const, rootKey: localRoot.value.trim()},
  right: {kind: selectedConnection.value?.kind || 'nas', connectionId: connectionId.value, rootKey: remoteRoot.value.trim()},
  sample: sample.value,
  ...(suggestionId.value ? {suggestionId: suggestionId.value} : {}),
})
const formKey = computed(() => JSON.stringify(payload()))
const canConfirm = computed(() => Boolean(report.value && previewKey.value === formKey.value))
const reportStats = computed(() => {
  const current = report.value
  if (!current) return []
  return [
    {key: 'linked', value: current.linked, alert: false},
    {key: 'alreadyLinked', value: current.alreadyLinked, alert: false},
    {key: 'missing', value: current.missing, alert: true},
    {key: 'sizeMismatch', value: current.sizeMismatch, alert: true},
    {key: 'occupied', value: current.occupied, alert: true},
    {key: 'sampleMismatch', value: current.sampleMismatch, alert: true},
  ]
})
const reportIcons: Record<string, string> = {
  linked: 'mdi-link-variant',
  alreadyLinked: 'mdi-check-all',
  missing: 'mdi-file-question-outline',
  sizeMismatch: 'mdi-resize',
  occupied: 'mdi-file-lock-outline',
  sampleMismatch: 'mdi-file-alert-outline',
}
const problemItems = computed(() => (report.value?.items || []).filter((item: SourceRootLinkItem) => item.status !== 'linked' && item.status !== 'already_linked'))

const aliasIcon = (alias: StorageAliasInput) => {
  if (alias.kind === 'local') return 'mdi-folder-outline'
  if (alias.kind === 'gdrive') return 'mdi-google-drive'
  if (alias.kind === 'nas') return 'mdi-nas'
  return 'mdi-cloud-outline'
}
const connectionName = (alias: StorageAliasInput) => connections.value.find(connection => connection.id === alias.connectionId)?.name
const aliasPath = (alias: StorageAliasInput) => {
  if (alias.kind === 'local') return alias.rootKey
  const name = connectionName(alias)
  const folder = alias.rootKey || t('sourceMapping.remote_root_placeholder')
  return name ? `${name} · ${folder}` : folder
}
const aliasItems = (source: StorageSource) => [
  {title: t('sourceMapping.automatic'), value: null},
  ...source.aliases.map(alias => ({title: aliasPath(alias), value: alias.id})),
]

watch(connectionId, () => { remoteRootLabel.value = '' })
watch(remoteRoot, value => {
  if (remoteRootLabel.value && value !== remoteRootLabel.value) remoteRootLabel.value = ''
})

async function load() {
  const [mapping, matches, nas, cloud, hints] = await Promise.all([
    apiClient.get<{sources: StorageSource[]}>('/api/source-mapping'),
    apiClient.get<{suggestions: SourceRootSuggestion[]}>('/api/source-mapping/matches'),
    apiClient.get<NasConnection[]>('/api/nas/connections'),
    apiClient.get<CloudAccount[]>('/api/cloud-accounts'),
    apiClient.get<{volumes: Array<{rootKey: string; label: string}>}>('/api/source-mapping/suggestions').catch(() => ({data: {volumes: []}})),
  ])
  sources.value = mapping.data.sources || []
  suggestions.value = matches.data.suggestions || []
  volumes.value = hints.data.volumes || []
  connections.value = [
    ...nas.data.map(connection => ({
      id: connection.id, name: connection.name, kind: 'nas' as const,
      subtitle: connection.protocol.toUpperCase(), icon: 'mdi-nas', nas: connection,
    })),
    ...cloud.data.filter(account => account.authenticated).map(account => ({
      id: account.id, name: account.name, kind: account.provider,
      subtitle: t('sources.catalog.kinds.' + account.provider), icon: 'mdi-cloud-outline', cloud: account,
    })),
  ]
  if (!connectionId.value && connections.value[0]) connectionId.value = connections.value[0].id
}

function review(suggestion: SourceRootSuggestion) {
  emit('review')
  const local = suggestion.left.kind === 'local' ? suggestion.left : suggestion.right
  const remote = suggestion.left.kind === 'local' ? suggestion.right : suggestion.left
  localRoot.value = local.rootKey
  remoteRoot.value = remote.rootKey
  remoteRootLabel.value = ''
  if (remote.connectionId) connectionId.value = remote.connectionId
  suggestionId.value = suggestion.id
  report.value = null
  void preview()
}

function stop() {
  abort?.abort()
}

async function run(next: typeof action.value, work: (signal: AbortSignal) => Promise<void>) {
  abort?.abort()
  const controller = new AbortController()
  abort = controller
  suggestionError.value = next === 'refresh'
  pending.value = true; action.value = next; error.value = ''
  try { await work(controller.signal) }
  catch {
    if (stopped(controller.signal)) {
      if (next === 'confirm') await load().catch(() => {})
      return
    }
    error.value = t('sourceMapping.failed')
  } finally {
    if (abort === controller) abort = null
    pending.value = false; action.value = ''
  }
}

watch(() => suggestions.value.length, count => emit('suggestionsChanged', count), {immediate: true})

async function refreshSuggestions() {
  await run('refresh', async signal => {
    suggestions.value = (await apiClient.post<{suggestions: SourceRootSuggestion[]}>('/api/source-mapping/matches/refresh', undefined, requestConfig(signal))).data.suggestions || []
    emit('mappingChanged')
  })
  if (props.minimal && (suggestions.value.length || error.value)) emit('suggestionsChanged', suggestions.value.length, true)
}

async function dismiss(id: string) {
  suggestionError.value = true
  pending.value = true; action.value = 'dismiss'; error.value = ''
  try {
    suggestions.value = (await apiClient.post<{suggestions: SourceRootSuggestion[]}>(`/api/source-mapping/matches/${id}/dismiss`)).data.suggestions || []
    emit('mappingChanged')
  }
  catch { error.value = t('sourceMapping.failed') }
  finally { pending.value = false; action.value = '' }
}

async function preview() {
  report.value = null; previewKey.value = ''
  await run('preview', async signal => {
    report.value = (await apiClient.post<SourceRootLinkReport>('/api/source-mapping/preview', payload(), requestConfig(signal))).data
    previewKey.value = formKey.value
  })
}

async function confirm() {
  await run('confirm', async signal => {
    const result = await apiClient.post<{report: SourceRootLinkReport}>('/api/source-mapping/confirm', payload(), requestConfig(signal))
    report.value = result.data.report
    previewKey.value = formKey.value
    emit('mappingChanged')
    suggestionId.value = ''
    await load()
  })
}

async function setPreference(sourceId: string, aliasId: string | null) {
  await apiClient.post(`/api/source-mapping/${sourceId}/preference`, {aliasId})
  await load()
}

function openLocalBrowser() {
  browserLoader.value = undefined
  browserTitles.value = {}
  browserPath.value = localRoot.value.trim()
  pathFromBrowser = path => path
  remoteLabelFromBrowser = () => ''
  browserOpen.value = true
}

function openRemoteBrowser() {
  const connection = selectedConnection.value
  if (!connection) return
  browserTitles.value = {}
  pathFromBrowser = path => path
  remoteLabelFromBrowser = () => ''
  if (connection.nas) {
    browserPath.value = nasBrowserPath(connection.nas.root, remoteRoot.value.trim())
    browserLoader.value = input => listNasDirectory(connection.nas!, input)
    browserTitles.value = {[nasBrowserPath(connection.nas.root, '')]: connection.name}
    pathFromBrowser = path => nasRelativePath(connection.nas!.root, path)
  } else if (connection.cloud) {
    const root = '/' + connection.name.replaceAll('/', '／')
    const folderKey = (path: string) => path === root ? '' : decodeURIComponent(path.slice(path.lastIndexOf('/') + 1))
    const key = remoteRoot.value.trim()
    browserPath.value = !key || key === 'root' ? root : `${root}/${encodeURIComponent(key)}`
    browserLoader.value = input => listCloudFolders(connection.cloud!.id, root, input)
    browserTitles.value = {[root]: connection.name}
    pathFromBrowser = folderKey
    remoteLabelFromBrowser = path => path === root ? '' : path.slice(path.lastIndexOf('/') + 1)
  } else {
    return
  }
  const loadDirectory = browserLoader.value
  if (loadDirectory) {
    const titles = browserTitles.value
    browserLoader.value = async input => {
      const result = await loadDirectory(input)
      for (const entry of result.entries) titles[entry.path] = entry.name
      return result
    }
  }
  browserOpen.value = true
}

function applyBrowsedFolder(paths: string[]) {
  const path = paths[0]
  if (!path) return
  if (!browserLoader.value) {
    localRoot.value = pathFromBrowser(path)
    return
  }
  remoteRoot.value = pathFromBrowser(path)
  remoteRootLabel.value = remoteLabelFromBrowser(path)
}

onMounted(() => { void load().catch(() => {}) })
onBeforeUnmount(() => { abort?.abort() })
</script>

<style scoped>
.source-mapping { display: grid; gap: 16px; }
.source-mapping__toolbar { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px 16px; }
.source-mapping__toolbar-hint { flex: 1 1 240px; margin: 0; font-size: .75rem; line-height: 1.5; color: rgba(var(--v-theme-on-surface), .6); }
.source-mapping__toolbar-actions { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
.source-mapping__suggestions { display: grid; gap: 10px; }
.source-mapping__suggestion { display: grid; gap: 8px; padding: 12px 14px; border: 1px solid rgba(var(--v-theme-primary), .16); border-radius: 14px; background: rgba(var(--v-theme-primary), .04); }
.source-mapping__pair { display: grid; grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr); gap: 8px; align-items: center; }
.source-mapping__pair-side { display: flex; align-items: center; gap: 8px; min-width: 0; font-size: .8125rem; }
.source-mapping__pair-side span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-family: monospace; }
.source-mapping__pair-link { color: rgb(var(--v-theme-primary)); }
.source-mapping__match { margin: 0; font-size: .75rem; color: rgba(var(--v-theme-on-surface), .65); }
.source-mapping__suggestion-actions { display: flex; flex-wrap: wrap; gap: 4px; }
.source-mapping__alert { margin: 0; }
.source-mapping__sides { display: grid; grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr); gap: 12px; align-items: stretch; }
.source-mapping__side { display: grid; gap: 12px; align-content: start; padding: 14px; border: 1px solid rgba(var(--v-theme-on-surface), .1); border-radius: 16px; background: rgba(var(--v-theme-on-surface), .02); }
.source-mapping__side-head { display: flex; align-items: flex-start; gap: 10px; }
.source-mapping__side-icon { display: grid; place-items: center; width: 32px; height: 32px; flex-shrink: 0; border-radius: 10px; color: rgb(var(--v-theme-primary)); background: rgba(var(--v-theme-primary), .08); }
.source-mapping__side-head strong { display: block; font-size: .8125rem; line-height: 1.4; }
.source-mapping__side-head p { margin: 2px 0 0; font-size: .75rem; line-height: 1.45; color: rgba(var(--v-theme-on-surface), .6); }
.source-mapping__join { display: grid; place-items: center; color: rgb(var(--v-theme-primary)); }
.source-mapping__volumes { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
.source-mapping__volumes > span { font-size: .75rem; color: rgba(var(--v-theme-on-surface), .6); }
.source-mapping__connection { display: inline-flex; align-items: center; gap: 6px; min-width: 0; }
.source-mapping__connection small { color: rgba(var(--v-theme-on-surface), .55); }
.source-mapping__picked { margin: -4px 0 0; font-size: .75rem; color: rgba(var(--v-theme-on-surface), .6); }
.source-mapping__sample { padding-block: 6px; }
.source-mapping__sample :deep(.v-label) { opacity: 1; white-space: normal; overflow-wrap: anywhere; }
.source-mapping__actions { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 8px; }
.source-mapping__report { display: grid; gap: 10px; }
.source-mapping__stats { display: grid; grid-template-columns: repeat(6, minmax(0, 1fr)); gap: 8px; }
.source-mapping__stat { display: grid; gap: 2px; padding: 10px 12px; border-radius: 12px; background: rgba(var(--v-theme-on-surface), .035); }
.source-mapping__stat strong { font-size: 1.05rem; font-variant-numeric: tabular-nums; }
.source-mapping__stat span { font-size: .6875rem; line-height: 1.35; color: rgba(var(--v-theme-on-surface), .6); }
.source-mapping__stat--alert { background: rgba(var(--v-theme-error), .07); }
.source-mapping__stat--alert strong { color: rgb(var(--v-theme-error)); }
.source-mapping__stale { margin: 0; font-size: .75rem; color: rgba(var(--v-theme-on-surface), .6); }
.source-mapping__problems { border-top: 1px solid rgba(var(--v-theme-on-surface), .08); padding-top: 8px; }
.source-mapping__problems summary { cursor: pointer; font-size: .8125rem; font-weight: 500; }
.source-mapping__problems ul { list-style: none; margin: 8px 0 0; padding: 0; max-height: 220px; overflow: auto; }
.source-mapping__problems li { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; padding-block: 5px; }
.source-mapping__status { font-size: .6875rem; padding: 1px 8px; border-radius: 999px; background: rgba(var(--v-theme-on-surface), .06); }
.source-mapping__status--missing, .source-mapping__status--occupied, .source-mapping__status--size_mismatch, .source-mapping__status--sample_mismatch { color: rgb(var(--v-theme-error)); background: rgba(var(--v-theme-error), .08); }
.source-mapping__path { font-family: monospace; font-size: .75rem; overflow-wrap: anywhere; }
.source-mapping__mapped { display: grid; gap: 10px; }
.source-mapping__mapped h4 { margin: 4px 0 0; font-size: .8125rem; font-weight: 600; }
.source-mapping__source { display: grid; gap: 10px; padding: 12px 14px; border: 1px solid rgba(var(--v-theme-on-surface), .08); border-radius: 14px; }
.source-mapping__source-head { display: grid; gap: 8px; }
.source-mapping__aliases { display: flex; flex-wrap: wrap; gap: 6px; }
.source-mapping__alias { display: inline-flex; align-items: center; gap: 5px; max-width: 100%; padding: 3px 8px; border-radius: 999px; font-size: .75rem; font-family: monospace; background: rgba(var(--v-theme-on-surface), .05); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
@media (max-width: 800px) {
  .source-mapping__sides, .source-mapping__pair { grid-template-columns: minmax(0, 1fr); }
  .source-mapping__join, .source-mapping__pair-link { justify-self: center; transform: rotate(90deg); }
  .source-mapping__stats { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .source-mapping__actions > .v-btn { flex: 1; }
}

.source-mapping__controls, .source-mapping__sample-row { display: contents; }
.source-mapping__icon-action { display: inline-flex; align-items: center; }
.source-mapping__sr { position: absolute !important; width: 1px; height: 1px; padding: 0; margin: -1px; overflow: hidden; clip: rect(0, 0, 0, 0); white-space: nowrap; border: 0; }
.source-mapping--minimal { gap: 12px; container-type: inline-size; }
.source-mapping--minimal .source-mapping__sides { gap: 8px; }
.source-mapping--minimal .source-mapping__side { gap: 10px; padding: 12px; border-radius: 14px; background: rgb(var(--v-theme-surface)); }
.source-mapping--minimal .source-mapping__side-head { align-items: center; gap: 8px; }
.source-mapping--minimal .source-mapping__side-icon { width: 28px; height: 28px; border-radius: 8px; }
.source-mapping__side-title { display: flex; align-items: center; gap: 2px; min-width: 0; }
.source-mapping--minimal .source-mapping__join .v-icon { font-size: 18px !important; }
.source-mapping__volumes-icon { display: inline-flex; align-items: center; }
.source-mapping--minimal .source-mapping__controls--minimal { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px 16px; }
.source-mapping--minimal .source-mapping__controls--minimal > .source-mapping__sample-row { display: flex; align-items: center; gap: 2px; min-width: 0; }
.source-mapping--minimal .source-mapping__sample { flex: 0 1 auto; padding-block: 0; }
.source-mapping--minimal .source-mapping__sample .text-body-1 { font-size: .8125rem !important; }
.source-mapping--minimal .source-mapping__sample :deep(.v-label > .ml-4) { margin-left: 8px !important; }
.source-mapping--minimal .source-mapping__actions { margin-inline-start: auto; }
.source-mapping--minimal .source-mapping__stats { display: flex; flex-wrap: wrap; gap: 6px; }
.source-mapping--minimal .source-mapping__stat--minimal { display: inline-flex; align-items: center; gap: 7px; padding: 7px 12px; border-radius: 10px; cursor: default; }
.source-mapping--minimal .source-mapping__stat--minimal strong { font-size: .875rem; }
.source-mapping--minimal .source-mapping__stat--minimal > .v-icon { color: rgba(var(--v-theme-on-surface), .6); }
.source-mapping--minimal .source-mapping__stat--minimal.source-mapping__stat--alert > .v-icon { color: rgb(var(--v-theme-error)); }
.source-mapping--minimal .source-mapping__mapped { gap: 6px; }
.source-mapping--minimal .source-mapping__source { grid-template-columns: minmax(0, 1fr) minmax(180px, 240px); align-items: center; gap: 12px; padding: 10px 12px; background: rgb(var(--v-theme-surface)); }
.source-mapping--minimal .source-mapping__source-head { gap: 6px; min-width: 0; }
.source-mapping--minimal .source-mapping__source-head strong { font-size: .8125rem; overflow-wrap: anywhere; }

.source-mapping__suggestion--minimal {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 12px;
  padding: 10px 12px;
  border-radius: 12px;
}
.source-mapping__suggestion--minimal .source-mapping__pair { flex: 1 1 280px; min-width: 0; }
.source-mapping__match--minimal { display: inline-flex; align-items: center; gap: 5px; padding: 3px 8px; border-radius: 8px; background: rgba(var(--v-theme-primary), .08); cursor: default; }
.source-mapping__match--minimal strong { color: rgb(var(--v-theme-primary)); margin-inline-start: 3px; }
.source-mapping__suggestion--minimal .source-mapping__suggestion-actions { align-items: center; }

@container (max-width: 600px) {
  .source-mapping--minimal .source-mapping__sides,
  .source-mapping--minimal .source-mapping__source { grid-template-columns: minmax(0, 1fr); }
  .source-mapping--minimal .source-mapping__join { transform: rotate(90deg); justify-self: center; }
}
@media (max-width: 800px) {
  .source-mapping--minimal .source-mapping__actions { margin-inline-start: 0; width: 100%; }
}
</style>
