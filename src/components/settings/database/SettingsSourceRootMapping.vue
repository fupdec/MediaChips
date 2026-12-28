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

    <div class="source-mapping__sides">
      <template v-for="side in (['left', 'right'] as const)" :key="side">
      <div v-if="side === 'right'" class="source-mapping__join">
        <v-btn icon="mdi-swap-horizontal" size="small" variant="text" :disabled="pending"
          :aria-label="t('sourceMapping.swap')" :title="t('sourceMapping.swap')"
          data-testid="source-mapping-swap" @click="swapSides" />
      </div>
      <div class="source-mapping__side" :data-testid="'source-mapping-' + side">
        <div class="source-mapping__side-head">
          <span class="source-mapping__side-icon"><v-icon size="18">{{ aliasIcon(sideAlias(side)) }}</v-icon></span>
          <div :class="{'source-mapping__side-title': minimal}">
            <strong>{{ t(side === 'left' ? 'sourceMapping.previous_side' : 'sourceMapping.new_side') }}</strong>
            <SettingsInfoHint v-if="minimal" :text="sideHint(side)" />
            <p v-else>{{ sideHint(side) }}</p>
          </div>
        </div>
        <v-select :model-value="sides[side].source" :items="sourceItems(side)" item-title="title" item-value="value"
          class="compact-frosted-select" :menu-props="compactMenuProps" :list-props="compactListProps"
          :label="t('sourceMapping.source')" variant="outlined" density="compact" rounded="lg" hide-details
          :disabled="pending" @update:model-value="changeSource(side, $event)">
          <template #selection="{item}">
            <span class="source-mapping__connection" :title="[item.raw.title, item.raw.subtitle].filter(Boolean).join(' · ')">
              <v-icon size="14" aria-hidden="true">{{ item.raw.icon }}</v-icon>
              <span>{{ item.raw.title }}</span>
              <small v-if="item.raw.subtitle">{{ item.raw.subtitle }}</small>
            </span>
          </template>
          <template #item="{item, props: itemProps}">
            <v-list-item v-bind="itemProps" :prepend-icon="item.raw.icon">
              <template #title>
                <span class="source-mapping__connection" :title="[item.raw.title, item.raw.subtitle].filter(Boolean).join(' · ')">
                  <span>{{ item.raw.title }}</span>
                  <small v-if="item.raw.subtitle">{{ item.raw.subtitle }}</small>
                </span>
              </template>
            </v-list-item>
          </template>
        </v-select>
        <v-text-field :model-value="sides[side].root" @update:model-value="changeRoot(side, $event ?? '')"
          :label="t(sides[side].source === LOCAL ? 'sourceMapping.local_root' : 'sourceMapping.remote_root')"
          :placeholder="t(sides[side].source === LOCAL ? 'sourceMapping.local_placeholder' : 'sourceMapping.remote_root_placeholder')"
          variant="outlined" density="compact" rounded="lg" hide-details clearable
          :disabled="pending || !sideReady(side)" @keyup.enter="canPreview && preview()">
          <template #append-inner>
            <v-btn icon="mdi-folder-open-outline" size="x-small" variant="text" :disabled="pending || !canBrowse(side)"
              :aria-label="t('settings_labels.database.select_folder')" :title="t('settings_labels.database.select_folder')"
              @click="openBrowser(side)" />
          </template>
        </v-text-field>
        <p v-if="sides[side].label" class="source-mapping__picked">{{ t('sourceMapping.picked_folder', {name: sides[side].label}) }}</p>
        <div v-if="sides[side].source === LOCAL && volumes.length" class="source-mapping__volumes">
          <span v-if="minimal" v-tooltip:top="t('sourceMapping.volumes')" class="source-mapping__volumes-icon" tabindex="0" role="img" :aria-label="t('sourceMapping.volumes')">
            <v-icon size="18" aria-hidden="true">mdi-harddisk</v-icon>
          </span>
          <span v-else>{{ t('sourceMapping.volumes') }}</span>
          <v-chip v-for="volume in volumes" :key="volume.rootKey" size="small" variant="tonal" rounded="lg"
            :disabled="pending" :title="volume.rootKey" @click="changeRoot(side, volume.rootKey)">
            {{ volume.label }}
          </v-chip>
        </div>
      </div>
      </template>
    </div>

    <div class="source-mapping__controls" :class="{'source-mapping__controls--minimal': minimal}">
    <div class="source-mapping__sample-row">
    <v-switch v-model="loose" color="primary" hide-details inset :disabled="pending"
      class="settings-switch settings-switch--with-description source-mapping__sample"
      data-testid="source-mapping-loose">
      <template #label>
        <span class="d-flex flex-column ml-4">
          <span class="text-body-1 text-high-emphasis">{{ t('sourceMapping.loose') }}</span>
          <span v-if="!minimal" class="text-caption text-medium-emphasis mt-1">{{ t('sourceMapping.loose_hint') }}</span>
        </span>
      </template>
    </v-switch>
    <SettingsInfoHint v-if="minimal" :text="t('sourceMapping.loose_hint')" />
    </div>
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
      <v-btn v-tooltip:top="t('sourceMapping.replace.hint')" variant="tonal" rounded="lg" prepend-icon="mdi-folder-swap-outline"
        data-testid="source-root-replace" :loading="pending && action === 'replace-preview'"
        :disabled="pending || !canReplace" @click="previewReplace">
        {{ t('sourceMapping.replace.action') }}
      </v-btn>
      <v-btn v-if="pending && ['preview', 'confirm', 'replace-preview'].includes(action)" variant="tonal" color="error" rounded="lg"
        prepend-icon="mdi-stop" data-testid="source-root-mapping-stop" @click="stop">
        {{ t('common.stop') }}
      </v-btn>
    </div>
    </div>

    <Teleport :to="suggestionsTarget || 'body'" :disabled="!suggestionsTarget || !suggestionError">
    <v-alert v-if="error" type="error" variant="tonal" density="compact" class="source-mapping__alert" role="alert">{{ error }}</v-alert>

    </Teleport>
    <v-alert v-if="replacedCount !== null" type="success" variant="tonal" density="compact" class="source-mapping__alert"
      role="status" data-testid="source-root-replace-done">
      {{ t('sourceMapping.replace.done', {count: formatCount(replacedCount)}) }}
    </v-alert>
    <section v-if="replacement && replaceKey === rootsKey" class="root-replace" data-testid="source-root-replace-preview">
      <header class="root-replace__head">
        <span class="source-mapping__side-icon"><v-icon size="18" aria-hidden="true">mdi-folder-swap-outline</v-icon></span>
        <div>
          <strong>{{ t('sourceMapping.replace.title') }}</strong>
          <p>{{ t('sourceMapping.replace.safe') }}</p>
        </div>
      </header>

      <p v-if="!replacement.total && !replacement.occupied" class="root-replace__note">
        <v-icon size="18" aria-hidden="true">mdi-information-outline</v-icon>
        <span>{{ t('sourceMapping.no_library_files') }}</span>
      </p>
      <div v-else class="root-replace__stats">
        <div v-for="stat in replaceStats" :key="stat.key" class="root-replace__stat" :class="stat.tone && 'root-replace__stat--' + stat.tone">
          <v-icon size="20" aria-hidden="true">{{ stat.icon }}</v-icon>
          <div>
            <strong>{{ stat.value }}</strong>
            <span>{{ t('sourceMapping.replace.stats.' + stat.key) }}</span>
          </div>
        </div>
      </div>

      <div v-if="replaceExample.length" class="root-replace__example">
        <span class="root-replace__caption">{{ t('sourceMapping.replace.example') }}</span>
        <div v-for="row in replaceExample" :key="row.key" class="root-replace__path" :class="'root-replace__path--' + row.key">
          <span class="root-replace__label">{{ t('sourceMapping.replace.' + row.key) }}</span>
          <span class="root-replace__source"><v-icon size="14" aria-hidden="true">{{ row.icon }}</v-icon>{{ row.source }}</span>
          <span class="root-replace__file" :title="formatDisplayPath(row.path)">{{ formatDisplayPath(row.path) }}</span>
        </div>
      </div>

      <p v-if="replacement.total && replacement.found < replacement.checked" class="root-replace__note"
        :class="replacement.found ? 'root-replace__note--warning' : 'root-replace__note--error'" role="status">
        <v-icon size="18" aria-hidden="true">mdi-alert-outline</v-icon>
        <span>{{ replacement.found
          ? t('sourceMapping.replace.partial', {missing: replacement.checked - replacement.found, checked: replacement.checked})
          : t('sourceMapping.replace.not_confirmed') }}</span>
        <v-btn v-if="replacement.missing.length" size="small" variant="tonal" rounded="lg" class="root-replace__note-action"
          data-testid="source-root-missing-open" @click="missingOpen = true">
          {{ t('sourceMapping.replace.show_missing') }}
        </v-btn>
      </p>

      <div class="source-mapping__actions">
        <v-btn variant="text" rounded="lg" :disabled="pending" @click="replacement = null">{{ t('common.cancel') }}</v-btn>
        <v-btn v-if="replacement.total" variant="flat" color="primary" rounded="lg" prepend-icon="mdi-check" data-testid="source-root-replace-apply"
          :loading="pending && action === 'replace'" :disabled="pending || !replacement.found" @click="applyReplace">
          {{ t('sourceMapping.replace.apply') }}
        </v-btn>
      </div>
    </section>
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
      <p v-if="!report.items.length" class="text-caption text-medium-emphasis">{{ t('sourceMapping.no_library_files') }}</p>
      <details v-if="inexactItems.length" class="source-mapping__problems" data-testid="source-mapping-inexact">
        <summary>{{ t('sourceMapping.loose_items', {count: report.inexact || inexactItems.length}) }}</summary>
        <ul>
          <li v-for="item in inexactItems" :key="item.mediaId + ':' + item.toPath">
            <span class="source-mapping__status">{{ t('sourceMapping.difference.' + item.difference) }}</span>
            <span class="source-mapping__path">{{ formatDisplayPath(item.fromPath) }} → {{ formatDisplayPath(item.toPath) }}</span>
          </li>
        </ul>
        <p v-if="report.truncated" class="text-caption">{{ t('sourceMapping.report_truncated', {count: report.items.length}) }}</p>
      </details>
      <details v-if="problemItems.length" class="source-mapping__problems">
        <summary>{{ t('sourceMapping.report_items', {count: problemItems.length}) }}</summary>
        <ul>
          <li v-for="item in problemItems" :key="item.mediaId + ':' + item.relativePath">
            <span class="source-mapping__status" :class="'source-mapping__status--' + item.status">{{ t('sourceMapping.status.' + item.status) }}</span>
            <span class="source-mapping__path" :title="formatDisplayPath(item.fromPath) + ' → ' + formatDisplayPath(item.toPath)">{{ item.relativePath }}</span>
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
          class="compact-frosted-select" :menu-props="compactMenuProps" :list-props="compactListProps"
          :label="t('sourceMapping.preference')" variant="outlined" density="compact" rounded="lg" hide-details
          :disabled="pending" @update:model-value="value => setPreference(source.id, value)" />
      </article>
    </div>

    <DialogRootReplaceMissing v-if="replacement" v-model="missingOpen" :files="replacement.missing" :checked="replacement.checked" />
    <DialogBrowseFolder v-if="browserOpen" v-model="browserOpen" :initial-path="browserPath"
      :directory-loader="browserLoader" :path-titles="browserTitles" @confirm="applyBrowsedFolder" />
  </section>
</template>

<script setup lang="ts">
import {formatDisplayPath} from '@/utils/displayPath'
import {computed, onBeforeUnmount, onMounted, reactive, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {apiClient} from '@/services/apiClient'
import DialogBrowseFolder from '@/components/dialogs/DialogBrowseFolder.vue'
import DialogRootReplaceMissing from './DialogRootReplaceMissing.vue'
import SettingsInfoHint from '@/components/settings/SettingsInfoHint.vue'
import {listCloudFolders} from '@/services/cloudFolderBrowse'
import {listNasDirectory, nasBrowserPath, nasRelativePath} from '@/services/nasBrowse'
import type {BrowseDirectoryLoader} from '@/services/typedApi/browse'
import type {SourceRootLinkItem, SourceRootLinkReport, SourceRootReplacePreview, SourceRootReplaceResult, SourceRootSuggestion, StorageAliasInput, StorageSource} from '@shared/sourceRootMapping'
import type {NasConnection} from '@shared/nas'
import {parseNasMediaPath} from '@shared/remoteMedia'
import type {CloudAccount} from '@shared/cloudAccounts'
import {compactListProps, compactMenuProps} from '@/utils/compactFrostedSelect'
import '@/assets/styles/compact-frosted-select.css'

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
  previousOnly?: boolean
}

type Side = 'left' | 'right'
const LOCAL = '__local__'
const {t} = useI18n()
const sides = reactive<Record<Side, {source: string; root: string; label: string}>>({
  left: {source: LOCAL, root: '', label: ''},
  right: {source: LOCAL, root: '', label: ''},
})
let initialized = false
const sample = ref(false)
const loose = ref(false)
const pending = ref(false)
const action = ref<'refresh' | 'preview' | 'confirm' | 'dismiss' | 'replace-preview' | 'replace' | ''>('')
const error = ref('')
const suggestionError = ref(false)
const report = ref<SourceRootLinkReport | null>(null)
const previewKey = ref('')
const replacement = ref<SourceRootReplacePreview | null>(null)
const replaceKey = ref('')
const missingOpen = ref(false)
const replacedCount = ref<number | null>(null)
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
const browserSide = ref<Side>('left')
let abort: AbortController | null = null
const requestConfig = (signal: AbortSignal) => ({signal, timeout: 0})
const stopped = (signal: AbortSignal) => signal.aborted

const connectionFor = (side: Side) => connections.value.find(connection => connection.id === sides[side].source)
const sideReady = (side: Side) => sides[side].source === LOCAL || Boolean(connectionFor(side))
const canBrowse = (side: Side) => sides[side].source === LOCAL || Boolean(connectionFor(side) && !connectionFor(side)?.previousOnly)
const sideAlias = (side: Side): StorageAliasInput => {
  const connection = connectionFor(side)
  return sides[side].source === LOCAL
    ? {kind: 'local', rootKey: sides[side].root.trim()}
    : {kind: connection?.kind || 'nas', connectionId: sides[side].source, rootKey: sides[side].root.trim()}
}
const sourceItems = (side: Side) => [
  {title: t('sourceMapping.local_source'), value: LOCAL, subtitle: '', icon: 'mdi-folder-outline'},
  ...connections.value.filter(connection => side === 'left' || !connection.previousOnly || sides[side].source === connection.id)
    .map(connection => ({
      title: connection.name, value: connection.id, subtitle: connection.subtitle,
      icon: connection.kind === 'gdrive' ? 'mdi-google-drive' : connection.kind === 'nas' ? 'mdi-nas' : 'mdi-cloud-outline',
    })),
]
const sideHint = (side: Side) => {
  const parts = [t(side === 'left' ? 'sourceMapping.previous_hint' : 'sourceMapping.new_hint')]
  const connection = connectionFor(side)
  if (connection) {
    parts.push(t('sourceMapping.remote_root_hint'))
    if (side === 'left' && ['gdrive', 'onedrive', 'dropbox'].includes(connection.kind)) parts.push(t('sourceMapping.cloud_hint'))
  }
  return parts.join(' ')
}
function changeSource(side: Side, value: string | null) {
  const next = value || LOCAL
  if (sides[side].source === next) return
  sides[side] = {source: next, root: '', label: ''}
}
function changeRoot(side: Side, value: string) {
  sides[side].root = value
  sides[side].label = ''
}
function setSide(side: Side, alias: StorageAliasInput) {
  sides[side] = {source: alias.kind === 'local' ? LOCAL : alias.connectionId || '', root: alias.rootKey, label: ''}
}
function swapSides() {
  const left = {...sides.left}
  sides.left = {...sides.right}
  sides.right = left
}
const canPreview = computed(() => (['left', 'right'] as const).every(side =>
  sideReady(side) && (sides[side].source !== LOCAL || Boolean(sides[side].root.trim()))))
const payload = () => ({
  left: sideAlias('left'),
  right: sideAlias('right'),
  direction: 'forward' as const,
  sample: sample.value,
  ...(loose.value ? {loose: true} : {}),
  ...(suggestionId.value ? {suggestionId: suggestionId.value} : {}),
})
const roots = () => ({left: sideAlias('left'), right: sideAlias('right')})
const rootsKey = computed(() => JSON.stringify(roots()))
// Cloud files are saved by ID, so their paths cannot be derived from a folder.
const canReplace = computed(() => canPreview.value && Object.values(roots()).every(alias => alias.kind === 'local' || alias.kind === 'nas'))
const formKey = computed(() => JSON.stringify(payload()))
const canConfirm = computed(() => Boolean(report.value && previewKey.value === formKey.value))
const reportStats = computed(() => {
  const current = report.value
  if (!current) return []
  return [
    {key: 'linked', value: current.linked, alert: false},
    ...(current.inexact ? [{key: 'inexact', value: current.inexact, alert: false}] : []),
    {key: 'alreadyLinked', value: current.alreadyLinked, alert: false},
    {key: 'missing', value: current.missing, alert: true},
    {key: 'sizeMismatch', value: current.sizeMismatch, alert: true},
    {key: 'occupied', value: current.occupied, alert: true},
    {key: 'sampleMismatch', value: current.sampleMismatch, alert: true},
    ...(current.ambiguous ? [{key: 'ambiguous', value: current.ambiguous, alert: true}] : []),
  ]
})
const reportIcons: Record<string, string> = {
  linked: 'mdi-link-variant',
  inexact: 'mdi-file-compare',
  alreadyLinked: 'mdi-check-all',
  missing: 'mdi-file-question-outline',
  sizeMismatch: 'mdi-resize',
  occupied: 'mdi-file-lock-outline',
  sampleMismatch: 'mdi-file-alert-outline',
  ambiguous: 'mdi-file-question-outline',
}
const inexactItems = computed(() => (report.value?.items || []).filter(item => item.status === 'linked' && item.difference))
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

const formatCount = (value: number) => new Intl.NumberFormat().format(value)
const replaceStats = computed(() => {
  const current = replacement.value
  if (!current) return []
  return [
    {key: 'total', value: formatCount(current.total), icon: 'mdi-file-multiple-outline', tone: 'primary'},
    ...(current.checked ? [{
      key: 'checked', value: `${current.found} / ${current.checked}`, icon: 'mdi-file-search-outline',
      tone: current.found === current.checked ? 'success' : current.found ? 'warning' : 'error',
    }] : []),
    ...(current.occupied ? [{key: 'occupied', value: formatCount(current.occupied), icon: 'mdi-file-lock-outline', tone: ''}] : []),
  ]
})
/** Saved remote paths are URL-encoded and start with a connection ID; show them the way folders are named. */
const readablePath = (value: string, side: Side) => {
  const alias = sideAlias(side)
  const nas = parseNasMediaPath(value)
  return {
    icon: aliasIcon(alias), path: nas?.relativePath ?? value,
    source: alias.kind === 'local' ? t('sourceMapping.replace.local') : connectionName(alias) || t('sourceMapping.previous_connection'),
  }
}
const replaceExample = computed(() => {
  const example = replacement.value?.example
  return example ? [{key: 'before', ...readablePath(example.from, 'left')}, {key: 'after', ...readablePath(example.to, 'right')}] : []
})

async function load() {
  const [mapping, matches, nas, cloud, hints] = await Promise.all([
    apiClient.get<{sources: StorageSource[]}>('/api/source-mapping'),
    apiClient.get<{suggestions: SourceRootSuggestion[]}>('/api/source-mapping/matches').catch(() => ({data: {suggestions: [] as SourceRootSuggestion[]}})),
    apiClient.get<NasConnection[]>('/api/nas/connections').catch(() => ({data: [] as NasConnection[]})),
    apiClient.get<CloudAccount[]>('/api/cloud-accounts').catch(() => ({data: [] as CloudAccount[]})),
    apiClient.get<{
      volumes: Array<{rootKey: string; label: string}>
      previousConnections?: Array<{kind: StorageAliasInput['kind']; connectionId: string; label: string}>
    }>('/api/source-mapping/suggestions').catch(() => ({data: {volumes: [], previousConnections: []}})),
  ])
  sources.value = mapping.data.sources || []
  suggestions.value = matches.data.suggestions || []
  volumes.value = hints.data.volumes || []
  const available: ConnectionOption[] = [
    ...nas.data.map(connection => ({
      id: connection.id, name: connection.name, kind: 'nas' as const,
      subtitle: connection.protocol.toUpperCase(), icon: 'mdi-nas', nas: connection,
    })),
    ...cloud.data.map(account => ({
      id: account.id, name: account.name, kind: account.provider,
      subtitle: t('sources.catalog.kinds.' + account.provider), icon: 'mdi-cloud-outline', cloud: account,
    })),
  ]
  for (const previous of hints.data.previousConnections || []) {
    if (available.some(connection => connection.id === previous.connectionId)) continue
    available.push({
      id: previous.connectionId, name: previous.label, kind: previous.kind,
      subtitle: t('sourceMapping.previous_connection'), icon: 'mdi-cloud-off-outline', previousOnly: true,
    })
  }
  connections.value = available
  if (!initialized) {
    initialized = true
    const first = available.find(connection => !connection.previousOnly)
    if (first && sides.right.source === LOCAL && !sides.right.root) sides.right.source = first.id
  }
}

function review(suggestion: SourceRootSuggestion) {
  emit('review')
  initialized = true
  setSide('left', suggestion.reversed ? suggestion.right : suggestion.left)
  setSide('right', suggestion.reversed ? suggestion.left : suggestion.right)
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
  catch (err) {
    if (stopped(controller.signal)) {
      if (next === 'confirm') await load().catch(() => {})
      return
    }
    const code = (err as {response?: {data?: {code?: string}}})?.response?.data?.code
    error.value = code === 'destination_unavailable' ? t('sourceMapping.destination_unavailable')
      : code === 'cloud_folder_not_cataloged' ? t('sourceMapping.cloud_folder_not_cataloged')
      : code === 'replace_not_confirmed' ? t('sourceMapping.replace.not_confirmed')
      : code === 'overlapping_roots' ? t('sourceMapping.replace.overlapping')
      : code === 'source_busy' ? t('sourceMapping.replace.busy')
      : next === 'replace' || next === 'replace-preview' ? t('sourceMapping.replace.failed')
      : t('sourceMapping.failed')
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
  replacement.value = null; replacedCount.value = null; report.value = null; previewKey.value = ''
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

async function previewReplace() {
  missingOpen.value = false
  report.value = null; previewKey.value = ''; replacement.value = null; replacedCount.value = null
  await run('replace-preview', async signal => {
    const key = rootsKey.value
    replacement.value = (await apiClient.post<SourceRootReplacePreview>('/api/source-mapping/replace/preview', roots(), requestConfig(signal))).data
    replaceKey.value = key
  })
}

async function applyReplace() {
  await run('replace', async signal => {
    const result = await apiClient.post<SourceRootReplaceResult>('/api/source-mapping/replace', roots(), requestConfig(signal))
    replacement.value = null
    replacedCount.value = result.data.updated
    emit('mappingChanged')
    await load()
  })
}

async function setPreference(sourceId: string, aliasId: string | null) {
  await apiClient.post(`/api/source-mapping/${sourceId}/preference`, {aliasId})
  await load()
}

function openBrowser(side: Side) {
  const connection = connectionFor(side)
  const current = sides[side].root.trim()
  browserTitles.value = {}
  browserLoader.value = undefined
  browserSide.value = side
  if (sides[side].source === LOCAL) {
    browserPath.value = current
    pathFromBrowser = path => path
    remoteLabelFromBrowser = () => ''
    browserOpen.value = true
    return
  }
  if (!connection || connection.previousOnly) return
  if (connection.nas) {
    const nas = connection.nas
    browserPath.value = nasBrowserPath(nas.root, current)
    browserLoader.value = input => listNasDirectory(nas, input)
    browserTitles.value = {[nasBrowserPath(nas.root, '')]: connection.name}
    pathFromBrowser = path => nasRelativePath(nas.root, path)
    remoteLabelFromBrowser = () => ''
  } else if (connection.cloud) {
    const cloud = connection.cloud
    const root = '/' + cloud.name.replaceAll('/', '／')
    const folderKey = (path: string) => path === root ? '' : decodeURIComponent(path.slice(path.lastIndexOf('/') + 1))
    browserPath.value = !current || current === 'root' ? root : `${root}/${encodeURIComponent(current)}`
    browserLoader.value = input => listCloudFolders(cloud.id, root, input)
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
  const side = browserSide.value
  sides[side].root = pathFromBrowser(path)
  sides[side].label = browserLoader.value ? remoteLabelFromBrowser(path) : ''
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
.source-mapping__connection { display: inline-flex; align-items: center; gap: 8px; min-width: 0; max-width: 100%; font-size: .8125rem; font-weight: 500; line-height: 1.35; }
.source-mapping__connection > span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.source-mapping__connection > .v-icon { flex: none; }
.source-mapping__connection small { flex: none; max-width: 45%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: .6875rem; color: rgba(var(--v-theme-on-surface), .55); }
.source-mapping__picked { margin: -4px 0 0; font-size: .75rem; color: rgba(var(--v-theme-on-surface), .6); }
.source-mapping__sample { padding-block: 6px; }
.source-mapping__sample :deep(.v-label) { opacity: 1; white-space: normal; overflow-wrap: anywhere; }
.source-mapping__actions { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 8px; }
.source-mapping__report { display: grid; gap: 10px; }
.root-replace { display: grid; gap: 14px; padding: 16px; border: 1px solid rgba(var(--v-theme-primary), .2); border-radius: 16px; background: rgb(var(--v-theme-surface)); container-type: inline-size; }
.root-replace p { margin: 0; }
.root-replace__head { display: flex; align-items: center; gap: 10px; }
.root-replace__head strong { display: block; font-size: .875rem; line-height: 1.4; }
.root-replace__head p { font-size: .75rem; line-height: 1.45; color: rgba(var(--v-theme-on-surface), .6); }
.root-replace__stats { display: grid; grid-template-columns: repeat(auto-fit, minmax(170px, 1fr)); gap: 8px; }
.root-replace__stat { --tone: var(--v-theme-on-surface); display: flex; align-items: center; gap: 12px; padding: 12px 14px; border-radius: 12px; background: rgba(var(--tone), .06); }
.root-replace__stat > .v-icon { color: rgb(var(--tone)); }
.root-replace__stat strong { display: block; font-size: 1.25rem; line-height: 1.3; font-variant-numeric: tabular-nums; }
.root-replace__stat span { display: block; font-size: .75rem; line-height: 1.35; color: rgba(var(--v-theme-on-surface), .65); }
.root-replace__stat--primary { --tone: var(--v-theme-primary); }
.root-replace__stat--success { --tone: var(--v-theme-success); }
.root-replace__stat--warning { --tone: var(--v-theme-warning); }
.root-replace__stat--error { --tone: var(--v-theme-error); }
.root-replace__example { display: grid; gap: 6px; }
.root-replace__caption { font-size: .75rem; color: rgba(var(--v-theme-on-surface), .6); }
.root-replace__path { display: grid; grid-template-columns: 48px minmax(0, max-content) minmax(0, 1fr); align-items: center; gap: 10px; padding: 9px 12px; border-radius: 10px; background: rgba(var(--v-theme-on-surface), .035); }
.root-replace__path--after { background: rgba(var(--v-theme-primary), .07); }
.root-replace__label { font-size: .75rem; color: rgba(var(--v-theme-on-surface), .6); }
.root-replace__source { display: inline-flex; align-items: center; gap: 5px; max-width: 180px; padding: 2px 8px; border-radius: 999px; font-size: .75rem; overflow-wrap: anywhere; background: rgba(var(--v-theme-on-surface), .06); }
.root-replace__file { min-width: 0; font-size: .8125rem; line-height: 1.45; overflow-wrap: anywhere; }
.root-replace__note { display: flex; align-items: flex-start; gap: 10px; padding: 10px 12px; border-radius: 10px; font-size: .8125rem; line-height: 1.45; background: rgba(var(--v-theme-on-surface), .04); }
.root-replace__note > span { flex: 1; min-width: 0; }
.root-replace__note-action { flex-shrink: 0; align-self: center; }
.root-replace__note--warning { background: rgba(var(--v-theme-warning), .1); }
.root-replace__note--warning > .v-icon { color: rgb(var(--v-theme-warning)); }
.root-replace__note--error { background: rgba(var(--v-theme-error), .08); }
.root-replace__note--error > .v-icon { color: rgb(var(--v-theme-error)); }
@container (max-width: 560px) {
  .root-replace__path { grid-template-columns: auto minmax(0, 1fr); }
  .root-replace__note { flex-wrap: wrap; }
  .root-replace__note > span { flex-basis: calc(100% - 28px); }
  .root-replace__source { justify-self: start; }
  .root-replace__file { grid-column: 1 / -1; }
}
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
.source-mapping__status--missing, .source-mapping__status--occupied, .source-mapping__status--size_mismatch, .source-mapping__status--sample_mismatch, .source-mapping__status--ambiguous { color: rgb(var(--v-theme-error)); background: rgba(var(--v-theme-error), .08); }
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
