<template>
  <section id="settings-source-mapping" class="duplicates-panel source-mapping" data-testid="source-root-mapping">
    <div class="duplicates-panel__heading">
      <span class="duplicates-panel__icon"><v-icon size="20">mdi-folder-swap-outline</v-icon></span>
      <div>
        <h3>{{ t('sourceMapping.title') }}</h3>
        <p>{{ t('sourceMapping.hint') }}</p>
      </div>
    </div>

    <div class="source-mapping__toolbar">
      <p class="source-mapping__toolbar-hint">{{ t('sourceMapping.suggestion_hint') }}</p>
      <v-btn size="small" variant="tonal" rounded="lg" prepend-icon="mdi-magnify"
        :loading="pending && action === 'refresh'" :disabled="pending" @click="refreshSuggestions">
        {{ t('sourceMapping.refresh_suggestions') }}
      </v-btn>
    </div>

    <div v-if="suggestions.length" class="source-mapping__suggestions">
      <article v-for="suggestion in suggestions" :key="suggestion.id" class="source-mapping__suggestion">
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
        <p class="source-mapping__match">{{ t('sourceMapping.suggestion_match', {count: suggestion.matchCount, overlap: Math.round(suggestion.overlap * 100)}) }}</p>
        <div class="source-mapping__suggestion-actions">
          <v-btn size="small" variant="flat" color="primary" rounded="lg" :disabled="pending" @click="review(suggestion)">{{ t('sourceMapping.suggestion_review') }}</v-btn>
          <v-btn size="small" variant="text" rounded="lg" :disabled="pending" @click="dismiss(suggestion.id)">{{ t('sourceMapping.suggestion_dismiss') }}</v-btn>
        </div>
      </article>
    </div>

    <v-alert v-if="!connections.length" type="info" variant="tonal" density="compact" class="source-mapping__alert">
      {{ t('sourceMapping.no_connections') }}
    </v-alert>

    <div class="source-mapping__sides">
      <div class="source-mapping__side">
        <div class="source-mapping__side-head">
          <span class="source-mapping__side-icon"><v-icon size="18">mdi-folder-outline</v-icon></span>
          <div>
            <strong>{{ t('sourceMapping.local_side') }}</strong>
            <p>{{ t('sourceMapping.local_root_hint') }}</p>
          </div>
        </div>
        <v-text-field v-model="localRoot" :label="t('sourceMapping.local_root')" :placeholder="t('sourceMapping.local_placeholder')"
          variant="outlined" density="compact" rounded="lg" hide-details clearable :disabled="pending"
          @keyup.enter="canPreview && preview()">
          <template #append-inner>
            <v-btn icon="mdi-folder-open-outline" size="x-small" variant="text" :disabled="pending"
              :aria-label="t('settings_labels.database.select_folder')" :title="t('settings_labels.database.select_folder')"
              @click="openLocalBrowser" />
          </template>
        </v-text-field>
        <div v-if="volumes.length" class="source-mapping__volumes">
          <span>{{ t('sourceMapping.volumes') }}</span>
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
          <div>
            <strong>{{ t('sourceMapping.remote_side') }}</strong>
            <p>{{ t('sourceMapping.remote_root_hint') }}</p>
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
        <v-text-field v-model="remoteRoot" :label="t('sourceMapping.remote_root')" :placeholder="t('sourceMapping.remote_root_placeholder')"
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

    <div class="source-mapping__options">
      <v-switch v-model="sample" color="primary" density="compact" hide-details inset :disabled="pending"
        :label="t('sourceMapping.sample')" />
      <p>{{ t('sourceMapping.sample_hint') }}</p>
    </div>

    <div class="source-mapping__actions">
      <v-btn variant="tonal" rounded="lg" prepend-icon="mdi-file-compare"
        :loading="pending && action === 'preview'" :disabled="pending || !canPreview" @click="preview">
        {{ t('sourceMapping.preview') }}
      </v-btn>
      <v-btn variant="flat" color="primary" rounded="lg" prepend-icon="mdi-link-variant"
        :loading="pending && action === 'confirm'" :disabled="pending || !canConfirm" @click="confirm">
        {{ t('sourceMapping.confirm') }}
      </v-btn>
    </div>

    <v-alert v-if="error" type="error" variant="tonal" density="compact" class="source-mapping__alert" role="alert">{{ error }}</v-alert>

    <div v-if="report" class="source-mapping__report" data-testid="source-root-mapping-report">
      <div class="source-mapping__stats">
        <div v-for="stat in reportStats" :key="stat.key" class="source-mapping__stat" :class="{'source-mapping__stat--alert': stat.alert && stat.value}">
          <strong>{{ stat.value }}</strong>
          <span>{{ t('sourceMapping.stats.' + stat.key) }}</span>
        </div>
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
import {computed, onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {apiClient} from '@/services/apiClient'
import DialogBrowseFolder from '@/components/dialogs/DialogBrowseFolder.vue'
import {listCloudFolders} from '@/services/cloudFolderBrowse'
import {listNasDirectory, nasBrowserPath, nasRelativePath} from '@/services/nasBrowse'
import type {BrowseDirectoryLoader} from '@/services/typedApi/browse'
import type {SourceRootLinkItem, SourceRootLinkReport, SourceRootSuggestion, StorageAliasInput, StorageSource} from '@shared/sourceRootMapping'
import type {NasConnection} from '@shared/nas'
import type {CloudAccount} from '@shared/cloudAccounts'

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

async function refreshSuggestions() {
  pending.value = true; action.value = 'refresh'; error.value = ''
  try { suggestions.value = (await apiClient.post<{suggestions: SourceRootSuggestion[]}>('/api/source-mapping/matches/refresh')).data.suggestions || [] }
  catch { error.value = t('sourceMapping.failed') }
  finally { pending.value = false; action.value = '' }
}

async function dismiss(id: string) {
  pending.value = true; action.value = 'dismiss'; error.value = ''
  try { suggestions.value = (await apiClient.post<{suggestions: SourceRootSuggestion[]}>(`/api/source-mapping/matches/${id}/dismiss`)).data.suggestions || [] }
  catch { error.value = t('sourceMapping.failed') }
  finally { pending.value = false; action.value = '' }
}

async function preview() {
  pending.value = true; action.value = 'preview'; error.value = ''
  report.value = null; previewKey.value = ''
  try {
    report.value = (await apiClient.post<SourceRootLinkReport>('/api/source-mapping/preview', payload())).data
    previewKey.value = formKey.value
  } catch { error.value = t('sourceMapping.failed') }
  finally { pending.value = false; action.value = '' }
}

async function confirm() {
  pending.value = true; action.value = 'confirm'; error.value = ''
  try {
    const result = await apiClient.post<{report: SourceRootLinkReport}>('/api/source-mapping/confirm', payload())
    report.value = result.data.report
    previewKey.value = formKey.value
    suggestionId.value = ''
    await load()
  } catch { error.value = t('sourceMapping.failed') }
  finally { pending.value = false; action.value = '' }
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
</script>

<style scoped>
.duplicates-panel { padding: var(--settings-card-padding, 20px); border: 1px solid rgba(var(--v-theme-on-surface), .09); border-radius: 18px; background: rgb(var(--v-theme-surface)); }
.duplicates-panel__heading { display: flex; align-items: flex-start; gap: 12px; margin-bottom: var(--settings-heading-gap, 12px); }
.duplicates-panel__icon { display: grid; place-items: center; width: 36px; height: 36px; flex-shrink: 0; border-radius: 11px; color: rgb(var(--v-theme-primary)); background: rgba(var(--v-theme-primary), .08); }
.duplicates-panel__heading h3 { font-size: .9375rem; font-weight: 600; line-height: 1.5; }
.duplicates-panel__heading p { margin: 3px 0 0; font-size: .8125rem; line-height: 1.5; color: rgba(var(--v-theme-on-surface), .6); }
.source-mapping { display: grid; gap: 16px; }
.source-mapping__toolbar { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px 16px; }
.source-mapping__toolbar-hint { flex: 1 1 240px; margin: 0; font-size: .75rem; line-height: 1.5; color: rgba(var(--v-theme-on-surface), .6); }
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
.source-mapping__options { display: grid; gap: 4px; }
.source-mapping__options p { margin: 0 0 0 48px; font-size: .75rem; line-height: 1.45; color: rgba(var(--v-theme-on-surface), .6); }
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
  .source-mapping__options p { margin-left: 0; }
}
</style>
