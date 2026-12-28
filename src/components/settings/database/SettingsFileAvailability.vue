<template>
  <SettingsHealthTask id="settings-file-availability" compact>
    <div class="availability">
      <div class="availability__header">
        <SettingsHealthSectionHeader
          :title="t('fileAvailability.title')"
          icon="file-check-outline"
          :hint="t('fileAvailability.hint')"
          :show-status="false"
          compact
        />
        <v-btn
          v-if="active"
          color="error"
          variant="tonal"
          size="small"
          :disabled="stopping"
          prepend-icon="mdi-stop"
          @click="stop"
        >
          {{ t(stopping ? 'maintenanceView.stoppingSearch' : 'common.stop') }}
        </v-btn>
        <v-btn
          v-else
          color="primary"
          variant="tonal"
          size="small"
          :disabled="blocked || trashing"
          prepend-icon="mdi-magnify"
          data-testid="check-file-availability"
          @click="start"
        >
          {{ t(report || stopped ? 'fileAvailability.recheck' : 'fileAvailability.start') }}
        </v-btn>
      </div>
      <HeavyTaskBlockedHint kind="findMissing" :active="active"/>

      <div v-if="active" class="mt-3" role="status">
        <div class="text-caption text-medium-emphasis mb-1">
          {{ t('fileAvailability.progress', {processed: counts.processed, total: counts.total}) }}
        </div>
        <v-progress-linear
          :model-value="counts.total ? counts.processed / counts.total * 100 : 0"
          :indeterminate="!counts.total"
          :aria-label="t('fileAvailability.title')"
          color="primary"
          height="4"
          rounded
        />
      </div>

      <v-alert v-if="error" type="error" variant="tonal" density="compact" class="mt-3">{{ error }}</v-alert>

      <div v-if="!active && (report || stopped)" class="availability__result" role="status">
        <div v-if="stopped || report?.stopped" class="availability__notice">
          {{ t('maintenanceView.searchStopped') }} ·
          {{ t('fileAvailability.progress', {processed: formatNumber(counts.processed), total: formatNumber(counts.total)}) }}
        </div>
        <div v-else-if="report?.total === 0" class="availability__notice">{{ t('fileAvailability.empty') }}</div>
        <div v-else-if="report && !report.missing && report.remote < report.total" class="availability__notice text-success">
          <v-icon icon="mdi-check-circle-outline" size="18"/>
          {{ t('fileAvailability.allAvailable') }}
        </div>
        <dl v-if="stats.length" class="availability__stats" :data-count="stats.length">
          <div v-for="stat in stats" :key="stat.key" class="availability__stat" :class="`availability__stat--${stat.key}`">
            <dt>
              <span class="availability__stat-icon" aria-hidden="true">
                <v-icon :icon="stat.icon" size="20"/>
              </span>
              <span>{{ t(stat.label) }}</span>
            </dt>
            <dd class="availability__stat-value">{{ formatNumber(stat.value) }}</dd>
            <dd class="availability__stat-share">
              <span class="availability__stat-track" aria-hidden="true">
                <span :style="{width: `${stat.ratio * 100}%`, minWidth: stat.ratio > 0 ? '3px' : '0'}"/>
              </span>
              <span class="availability__stat-percent">{{ formatShare(stat.ratio) }}</span>
            </dd>
          </div>
        </dl>
      </div>

      <v-alert
        v-if="!active && report?.disconnectedDrives?.length"
        type="warning"
        variant="tonal"
        density="compact"
        class="mt-3"
        data-testid="disconnected-drives-warning"
      >
        <div class="font-weight-medium">{{ t('missingMedia.driveDisconnected') }}</div>
        <div>{{ t('missingMedia.drivesWarning') }}</div>
        <ul class="availability__drives">
          <li v-for="drive in report.disconnectedDrives" :key="drive.drive">
            {{ t('missingMedia.driveCount', {drive: formatDisplayPath(drive.drive), count: formatNumber(drive.count)}) }}
          </li>
        </ul>
      </v-alert>

      <div v-if="!active && report?.folders.length" class="availability__list">
        <div class="availability__list-header">
          <div class="availability__list-heading">
            <div class="availability__list-title">
              {{ t('fileAvailability.foldersTitle') }}
              <span class="availability__badge">{{ formatNumber(report.folderCount) }}</span>
            </div>
            <div v-if="commonFolder" class="availability__common" :title="commonFolder">
              <v-icon icon="mdi-folder-outline" size="15"/>
              <span class="availability__path">{{ formatDisplayPath(commonFolder) }}</span>
            </div>
          </div>
          <v-btn
            v-if="canRestore"
            variant="tonal"
            color="primary"
            size="small"
            prepend-icon="mdi-folder-move-outline"
            data-testid="restore-file-paths"
            @click="emit('restore', commonFolder)"
          >
            {{ t('maintenanceView.restorePaths') }}
          </v-btn>
        </div>

        <div class="availability__columns" aria-hidden="true">
          <span>{{ t('fileAvailability.folderColumn') }}</span>
          <span>{{ t('fileAvailability.filesColumn') }}</span>
        </div>
        <ul class="availability__folders">
          <li v-for="folder in folderRows" :key="folder.folder">
            <details>
              <summary :title="formatDisplayPath(folder.folder) || t('fileAvailability.noPath')">
                <v-icon class="availability__chevron" icon="mdi-chevron-right" size="18"/>
                <span class="availability__folder">
                  <span class="availability__name">{{ folder.name || t('fileAvailability.noPath') }}</span>
                  <span v-if="folder.parent" class="availability__parent">{{ folder.parent }}</span>
                </span>
                <span class="availability__bar" aria-hidden="true">
                  <span :style="{width: `${folder.percent}%`}"/>
                </span>
                <span class="availability__count">{{ formatNumber(folder.count) }}</span>
              </summary>
              <div class="availability__files">
                <div v-for="(file, index) in folder.paths" :key="index" class="availability__file" :title="formatDisplayPath(file)">
                  <v-icon icon="mdi-file-outline" size="15"/>
                  <span class="availability__path">{{ availabilityFileName(formatDisplayPath(file), formatDisplayPath(folder.folder)) }}</span>
                </div>
                <div v-if="folder.count > folder.paths.length" class="availability__more-files">
                  {{ t('fileAvailability.moreFiles', {count: formatNumber(folder.count - folder.paths.length)}) }}
                </div>
              </div>
            </details>
          </li>
        </ul>
        <div v-if="report.folderCount > report.folders.length" class="availability__footer">
          {{ t('fileAvailability.moreFolders', {shown: formatNumber(report.folders.length), total: formatNumber(report.folderCount)}) }}
        </div>
      </div>

      <MissingMediaTrashList
        v-if="!active && report?.missingCards?.length && report.library"
        :cards="report.missingCards"
        :library="report.library"
        :disabled="blocked"
        @trashed="onTrashed"
        @skipped="onSkipped"
        @busy="trashing = $event"
      />
    </div>
  </SettingsHealthTask>
</template>

<script setup lang="ts">
import {formatDisplayPath} from '@/utils/displayPath'
import {computed, defineAsyncComponent, onBeforeUnmount, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import {availabilityFileName, availabilityFolderLabel, commonMissingFileFolder, withMissingMediaCards} from '@shared/fileAvailability'
import type {FileAvailabilityReport, FileAvailabilityResult, MissingMediaCard, TrashedMissingMedia} from '@shared/fileAvailability'
import {typedApi} from '@/services/typedApi'
import {useTasksStore} from '@/stores/tasks'
import {useHeavyTaskLock} from '@/composable/useHeavyTaskLock'
import SettingsHealthTask from './SettingsHealthTask.vue'
import SettingsHealthSectionHeader from './SettingsHealthSectionHeader.vue'
import HeavyTaskBlockedHint from '@/components/app/HeavyTaskBlockedHint.vue'

const MissingMediaTrashList = defineAsyncComponent(() => import('./MissingMediaTrashList.vue'))

const emit = defineEmits<{restore: [folder: string]}>()
const {t, locale} = useI18n()

const intlLocales: Record<string, string> = {cn: 'zh-CN', tw: 'zh-TW'}
const numberFormat = computed(() => {
  const language = locale?.value || 'en'
  return new Intl.NumberFormat(intlLocales[language] || language)
})
function formatNumber(value: number): string {
  return numberFormat.value.format(value)
}

const stats = computed(() => {
  const current = report.value
  if (!current) return []
  return [
    {key: 'missing', label: 'fileAvailability.missingLabel', icon: 'mdi-file-alert-outline', value: current.missing},
    {key: 'available', label: 'fileAvailability.availableLabel', icon: 'mdi-check-circle-outline', value: current.missing ? current.available : 0},
    {key: 'copies', label: 'fileAvailability.copiesLabel', icon: 'mdi-content-copy', value: current.availableCopies},
    {key: 'remote', label: 'fileAvailability.remoteLabel', icon: 'mdi-cloud-outline', value: current.remote},
  ].filter(stat => stat.value > 0).map(stat => ({
    ...stat,
    ratio: current.processed ? stat.value / current.processed : 0,
  }))
})

const percentFormat = computed(() => new Intl.NumberFormat(numberFormat.value.resolvedOptions().locale, {
  style: 'percent',
  maximumFractionDigits: 1,
}))
function formatShare(ratio: number): string {
  if (ratio > 0 && ratio < .001) return `<${percentFormat.value.format(.001)}`
  return percentFormat.value.format(ratio)
}

const canRestore = computed(() => Boolean(report.value?.restore || report.value?.folders.some(folder => folder.canRestore)))
const commonFolder = computed(() => {
  const current = report.value
  if (!current) return ''
  return current.restore ? current.restore.folder : commonMissingFileFolder(current.folders)
})
const folderRows = computed(() => {
  const folders = report.value?.folders || []
  const max = folders.reduce((value, folder) => Math.max(value, folder.count), 0)
  return folders.map(folder => ({
    ...folder,
    ...availabilityFolderLabel(folder.folder, commonFolder.value),
    percent: max ? Math.max(2, folder.count / max * 100) : 0,
  }))
})
const tasksStore = useTasksStore()
const {blocked} = useHeavyTaskLock('findMissing')

const active = ref(false)
const stopping = ref(false)
const stopped = ref(false)
const error = ref('')
const report = ref<FileAvailabilityReport | null>(null)
const counts = ref<FileAvailabilityResult>({
  total: 0, processed: 0, available: 0, availableCopies: 0, missing: 0, remote: 0,
})
let controller: AbortController | null = null
let disposed = false

function stop() {
  if (!controller) return
  stopping.value = true
  controller.abort()
}

const trashing = ref(false)
const removedCards = new Map<number, MissingMediaCard>()
let unsubscribeRestore: (() => void) | null = null

async function listenForRestore() {
  if (unsubscribeRestore) return
  const {onMissingMediaRestored} = await import('@/services/missingMediaService')
  if (disposed || unsubscribeRestore) return
  unsubscribeRestore = onMissingMediaRestored((library, ids) => {
    const current = report.value
    if (!current?.missingCards || (library !== null && current.library !== library)) return
    const restored: MissingMediaCard[] = []
    for (const id of ids) {
      const card = removedCards.get(id)
      if (card) {
        restored.push(card)
        removedCards.delete(id)
      }
    }
    if (restored.length) {
      report.value = withMissingMediaCards(current, [...current.missingCards, ...restored].sort((a, b) => a.id - b.id))
    }
  })
}

function onTrashed(items: TrashedMissingMedia[]) {
  const current = report.value
  if (!current?.missingCards) return
  const ids = new Set(items.map(item => item.id))
  for (const card of current.missingCards) {
    if (ids.has(card.id)) removedCards.set(card.id, card)
  }
  report.value = withMissingMediaCards(current, current.missingCards.filter(card => !ids.has(card.id)))
  void listenForRestore()
}

function onSkipped(items: MissingMediaCard[]) {
  const current = report.value
  if (!current?.missingCards) return
  const skipped = new Map(items.map(item => [item.id, item]))
  report.value = withMissingMediaCards(current, current.missingCards.map(card => {
    const item = skipped.get(card.id)
    if (!item?.disconnectedDrive) return card
    return {...card, disconnectedDrive: item.disconnectedDrive}
  }))
}

async function start() {
  if (active.value || trashing.value) return
  removedCards.clear()
  active.value = true
  stopping.value = false
  stopped.value = false
  error.value = ''
  report.value = null
  counts.value = {total: 0, processed: 0, available: 0, availableCopies: 0, missing: 0, remote: 0}

  let token: string | null = null
  let taskId: string | null = null
  try {
    token = await tasksStore.acquireHeavyTask('findMissing')
    if (!token || disposed) return
    controller = new AbortController()
    taskId = tasksStore.setTask({
      title: t('fileAvailability.title'),
      icon: 'file-check-outline',
      progress: 0,
      action: stop,
    })
    const currentTask = taskId
    await typedApi.streamFileAvailability({signal: controller.signal}, event => {
      if (event.type === 'error') throw new Error(event.message || t('fileAvailability.failed'))
      if (event.type === 'progress') {
        counts.value = event
        tasksStore.updateTask(currentTask, {
          progress: event.total ? event.processed / event.total * 100 : 0,
          subtitle: t('fileAvailability.progress', {processed: event.processed, total: event.total}),
        })
      }
      if (event.type === 'complete') {
        report.value = event
        counts.value = event
        if (event.missingCards?.length) void listenForRestore()
      }
    })
    if (!report.value && !stopping.value) throw new Error(t('maintenanceView.searchIncomplete'))
  } catch (err) {
    if ((err as Error).name === 'AbortError' || stopping.value) stopped.value = true
    else error.value = `${t('fileAvailability.failed')} ${(err as Error).message || ''}`.trim()
  } finally {
    if (taskId) tasksStore.removeTask(taskId)
    tasksStore.releaseHeavyTask(token)
    controller = null
    active.value = false
    stopping.value = false
  }
}

function invalidate() {
  if (active.value) return
  report.value = null
  stopped.value = false
  error.value = ''
}

defineExpose({invalidate})

onBeforeUnmount(() => {
  disposed = true
  controller?.abort()
  unsubscribeRestore?.()
})
</script>

<style scoped>
.availability__header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
}
.availability__header > :first-child {
  flex: 1;
  min-width: 0;
  margin-bottom: 0;
}
.availability__result {
  margin-top: 16px;
  font-size: .8125rem;
  line-height: 1.5;
}
.availability__notice {
  display: flex;
  align-items: center;
  gap: 6px;
}
.availability__notice + .availability {
  container-type: inline-size;
}
.availability__stats {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 180px), 1fr));
  gap: 12px;
  margin: 0;
}
.availability__stats[data-count="1"] { grid-template-columns: minmax(0, 1fr); }
.availability__stats[data-count="2"] { grid-template-columns: repeat(2, minmax(0, 1fr)); }
.availability__stats[data-count="3"] { grid-template-columns: repeat(3, minmax(0, 1fr)); }
.availability__stats[data-count="4"] { grid-template-columns: repeat(4, minmax(0, 1fr)); }
.availability__stat {
  --stat-color: var(--v-theme-primary);
  display: grid;
  grid-template-rows: subgrid;
  grid-row: span 3;
  row-gap: 12px;
  min-width: 0;
  padding: 14px 16px;
  border: 1px solid rgba(var(--stat-color), .2);
  border-radius: 14px;
  background:
    linear-gradient(145deg, rgba(var(--stat-color), .12), rgba(var(--stat-color), .025) 75%),
    rgb(var(--v-theme-surface));
  box-shadow: 0 1px 2px rgba(0, 0, 0, .03);
}
.availability__stat dt {
  display: flex;
  align-items: center;
  gap: 10px;
  color: rgba(var(--v-theme-on-surface), .78);
  font-size: .8125rem;
  font-weight: 500;
  line-height: 1.35;
  overflow-wrap: anywhere;
}
.availability__stat-icon {
  display: inline-flex;
  flex: 0 0 36px;
  align-items: center;
  justify-content: center;
  width: 36px;
  height: 36px;
  border-radius: 10px;
  color: rgb(var(--stat-color));
  background: rgba(var(--stat-color), .14);
}
.availability__stat-value {
  align-self: end;
  margin: 0;
  color: rgb(var(--v-theme-on-surface));
  font-size: 1.75rem;
  font-weight: 650;
  letter-spacing: -.025em;
  line-height: 1.15;
  font-variant-numeric: tabular-nums;
  overflow-wrap: anywhere;
}
.availability__stat-share {
  display: flex;
  align-items: center;
  align-self: end;
  gap: 10px;
  margin: 0;
}
.availability__stat-track {
  flex: 1;
  height: 5px;
  overflow: hidden;
  border-radius: 999px;
  background: rgba(var(--stat-color), .12);
}
.availability__stat-track > span {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: rgb(var(--stat-color));
}
.availability__stat-percent {
  flex: none;
  color: rgba(var(--v-theme-on-surface), .65);
  font-size: .75rem;
  font-weight: 500;
  font-variant-numeric: tabular-nums;
}
.availability__stat--missing { --stat-color: var(--v-theme-warning); }
.availability__stat--available { --stat-color: var(--v-theme-success); }
.availability__stat--copies { --stat-color: var(--v-theme-primary); }
.availability__stat--remote { --stat-color: var(--v-theme-info); }

@container (max-width: 760px) {
  .availability__stats[data-count="4"] {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
@container (max-width: 540px) {
  .availability__stats[data-count="3"] {
    grid-template-columns: minmax(0, 1fr);
  }
}
@container (max-width: 380px) {
  .availability__stats[data-count="2"],
  .availability__stats[data-count="4"] {
    grid-template-columns: minmax(0, 1fr);
  }
}
.availability__drives {
  margin: 6px 0 0;
  padding-inline-start: 20px;
  overflow-wrap: anywhere;
}
.availability__list {
  margin-top: 14px;
  overflow: hidden;
  border: 1px solid rgba(var(--v-theme-on-surface), .1);
  border-radius: 12px;
  background: rgb(var(--v-theme-surface));
}
.availability__list-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 10px 16px;
  padding: 12px 14px;
}
.availability__list-heading {
  flex: 1 1 220px;
  min-width: 0;
}
.availability__list-title {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  font-size: .875rem;
  font-weight: 600;
}
.availability__badge {
  padding: 1px 8px;
  border-radius: 999px;
  background: rgba(var(--v-theme-on-surface), .07);
  color: rgba(var(--v-theme-on-surface), .7);
  font-size: .75rem;
  font-weight: 500;
  font-variant-numeric: tabular-nums;
}
.availability__common {
  display: flex;
  align-items: center;
  gap: 5px;
  margin-top: 3px;
  color: rgba(var(--v-theme-on-surface), .6);
  font-size: .75rem;
}
.availability__columns {
  display: flex;
  justify-content: space-between;
  gap: 12px;
  padding: 7px 14px 7px 40px;
  border-block: 1px solid rgba(var(--v-theme-on-surface), .08);
  background: rgba(var(--v-theme-on-surface), .03);
  color: rgba(var(--v-theme-on-surface), .6);
  font-size: .75rem;
  font-weight: 500;
}
.availability__folders {
  list-style: none;
  padding: 0;
  margin: 0;
  max-height: 26rem;
  overflow-y: auto;
}
.availability__folders li + li {
  border-top: 1px solid rgba(var(--v-theme-on-surface), .07);
}
.availability__folders summary {
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 44px;
  padding: 8px 14px;
  cursor: pointer;
  list-style: none;
  font-size: .8125rem;
}
.availability__folders summary::-webkit-details-marker {
  display: none;
}
.availability__folders summary:hover {
  background: rgba(var(--v-theme-on-surface), .035);
}
.availability__folders summary:focus-visible {
  outline: 2px solid rgb(var(--v-theme-primary));
  outline-offset: -2px;
}
.availability__chevron {
  flex: none;
  color: rgba(var(--v-theme-on-surface), .5);
  transition: transform .15s ease;
}
details[open] > summary .availability__chevron {
  transform: rotate(90deg);
}
.availability__folder {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-width: 0;
  gap: 1px;
}
.availability__name,
.availability__parent {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.availability__name {
  font-weight: 500;
  line-height: 1.4;
}
.availability__parent {
  color: rgba(var(--v-theme-on-surface), .58);
  font-size: .75rem;
  line-height: 1.4;
}
.availability__bar {
  flex: 0 0 96px;
  height: 5px;
  margin-inline: 8px;
  overflow: hidden;
  border-radius: 999px;
  background: rgba(var(--v-theme-on-surface), .06);
}
.availability__bar > span {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: rgba(var(--v-theme-warning), .65);
}
.availability__count {
  flex: 0 0 64px;
  text-align: end;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}
.availability__path {
  min-width: 0;
  overflow-wrap: anywhere;
  user-select: text;
}
.availability__files {
  padding: 8px 14px 10px 40px;
  background: rgba(var(--v-theme-on-surface), .025);
  font-size: .75rem;
  line-height: 1.6;
  color: rgba(var(--v-theme-on-surface), .7);
}
.availability__file {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  padding-block: 2px;
}
.availability__file .v-icon {
  flex: none;
  margin-top: 2px;
}
.availability__more-files {
  margin-top: 4px;
  padding-inline-start: 21px;
}
.availability__footer {
  padding: 9px 14px;
  border-top: 1px solid rgba(var(--v-theme-on-surface), .08);
  color: rgba(var(--v-theme-on-surface), .6);
  font-size: .75rem;
}
@media (max-width: 600px) {
  .availability__header {
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
  }
  .availability__bar {
    display: none;
  }
  .availability__name,
  .availability__parent {
    white-space: normal;
    overflow-wrap: anywhere;
  }
  .availability__list-header > .v-btn {
    width: 100%;
  }
}
@media (prefers-reduced-motion: reduce) {
  .availability__chevron {
    transition: none;
  }
}
</style>
