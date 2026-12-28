<template>
  <div>
    <v-btn
      v-if="!hideActivator"
      id="database_backups"
      @click="open()"
      color="primary"
      rounded="pill"
      variant="flat"
      class="pr-4"
    >
      <v-icon icon="mdi-backup-restore" class="mr-2"/>
      {{ t('settings_labels.database.manage_backups') }}
    </v-btn>

    <v-dialog
      :fullscreen="xs"
      :model-value="dialog"
      @update:model-value="dialog = $event"
      max-width="720"
      scrollable
      persistent
      @click:outside="onClickOutside"
    >
      <v-card class="backups-dialog" rounded="xl">
        <DialogHeader
          icon="backup-restore"
          :header="`${t('settings_labels.database.backups_management')} · ${selectedDatabase?.name || ''}`"
          closable
          :close-disabled="busy || dialogsStore.process.show"
          @close="dialog = false"
        />

        <div class="backups-dialog__controls pt-6 pb-0 px-4 px-sm-6">
          <v-select
            v-model="databaseId"
            rounded="xl"
            :items="pickerDatabases"
            item-title="name"
            item-value="id"
            :label="t('settings_labels.database.backup_database')"
            :disabled="busy || dialogsStore.process.show"
            variant="outlined"
            density="compact"
            hide-details
            class="backups-database-picker mb-4"
          >
            <template #selection="{item}">
              <DatabasePickerEntry
                :database="item.raw"
                :size="databaseSizes[item.raw.id]"
                :backup-count="databaseBackupCounts[item.raw.id]"
              />
            </template>
            <template #item="{props: itemProps, item, index}">
              <v-list-item
                v-bind="itemProps"
                :title="undefined"
                :class="{'backups-database-picker__item--alternate': index % 2 === 1}"
              >
                <DatabasePickerEntry
                  :database="item.raw"
                  :size="databaseSizes[item.raw.id]"
                  :backup-count="databaseBackupCounts[item.raw.id]"
                />
              </v-list-item>
            </template>
          </v-select>
          <p class="backups-dialog__hint text-caption text-medium-emphasis mb-4">
            {{ t('settings_labels.database.backups_hint') }}
          </p>

          <div class="backups-toolbar mb-4">
            <BackupCreateButton
              :loading="creatingBackup"
              :disabled="backupLock.blocked.value"
              @create="createBackup"
            >
              <v-btn
                prepend-icon="mdi-plus"
                :text="t('settings_labels.database.create_backup')"
                color="success"
                variant="flat"
                rounded="pill"
                class="pr-4"
                :loading="creatingBackup"
                :disabled="backupLock.blocked.value"
                @click="createBackup(false)"
              />
            </BackupCreateButton>

            <div class="backups-toolbar__group">
              <v-btn
                v-tooltip:top="t('settings_labels.database.delete_backup')"
                icon="mdi-trash-can-outline"
                :aria-label="t('settings_labels.database.delete_backup')"
                color="error"
                variant="tonal"
                rounded="pill"
                size="small"
                :disabled="notSelected"
                @click="dialogDelete = true"
              />
              <v-btn
                v-tooltip:top="t('settings_labels.database.export_backup')"
                icon="mdi-export-variant"
                :aria-label="t('settings_labels.database.export_backup')"
                color="info"
                variant="tonal"
                rounded="pill"
                size="small"
                :disabled="notSelected"
                @click="dialogExport = true"
              />
              <v-btn
                v-tooltip:top="t('settings_labels.database.import_backup')"
                icon="mdi-import"
                :aria-label="t('settings_labels.database.import_backup')"
                color="primary"
                variant="tonal"
                rounded="pill"
                size="small"
                @click="dialogImport = true"
              />
            </div>
          </div>

          <div
            v-if="isLoaded && backups.length > 1"
            class="backups-list-bar mb-3"
          >
            <div class="backups-list-bar__meta">
              <StorageSummary
                :count="backups.length"
                :size="formatBackupSize(totalBackupSize)"
                :label="t('settings_labels.database.backups_button')"
                icon="mdi-backup-restore"
              />
              <span
                v-if="selected.length"
                class="backups-list-bar__selected text-caption"
              >
                {{ t('settings_labels.database.backups_selected', {count: selected.length}) }}
              </span>
            </div>

            <DeckSortPicker
              v-model="sortField"
              :items="sortOptions"
              :direction="sortDir"
              @toggle-direction="toggleSortDir"
            />
          </div>

        </div>

        <v-card-text class="backups-dialog__list pt-0 pb-5 px-4 px-sm-6">
          <div
            v-if="!isLoaded"
            class="backups-loading d-flex justify-center py-12"
          >
            <v-progress-circular indeterminate color="primary" size="36"/>
          </div>

          <div
            v-else-if="!backups.length"
            class="backups-empty text-center py-12 px-4"
          >
            <div class="backups-empty__icon mb-3" aria-hidden="true">
              <v-icon icon="mdi-backup-restore" size="28"/>
            </div>
            <div class="text-body-1 font-weight-medium mb-1">
              {{ t('settings_labels.database.no_backups') }}
            </div>
            <div class="text-caption text-medium-emphasis">
              {{ t('settings_labels.database.backups_empty_hint') }}
            </div>
          </div>

          <div v-else class="backups-list">
            <div
              v-for="backup in sortedBackups"
              :key="backup.date"
              class="backups-card"
              :class="{
                'backups-card--selected': isBackupSelected(backup),
                'backups-card--latest': isLatestBackup(backup),
              }"
              role="button"
              tabindex="0"
              @click="toggleBackup(backup)"
              @keydown.enter.prevent="toggleBackup(backup)"
              @keydown.space.prevent="toggleBackup(backup)"
            >
              <div
                class="backups-card__check"
                :class="{ 'backups-card__check--on': isBackupSelected(backup) }"
                aria-hidden="true"
              >
                <v-icon
                  v-if="isBackupSelected(backup)"
                  icon="mdi-check"
                  size="16"
                />
              </div>

              <div class="backups-card__icon" aria-hidden="true">
                <v-icon :icon="backup.auto ? 'mdi-history' : backup.databaseOnly ? 'mdi-database-outline' : 'mdi-archive-outline'" size="20"/>
              </div>

              <div class="backups-card__meta">
                <div class="backups-card__title-row">
                  <span class="backups-card__title">
                    {{ backupTitle(backup) }}
                  </span>
                  <v-chip
                    v-if="backupExactTime(backup)"
                    size="x-small"
                    variant="tonal"
                    prepend-icon="mdi-calendar-clock-outline"
                    class="backups-card__badge backups-card__date"
                  >
                    {{ backupExactTime(backup) }}
                  </v-chip>
                  <v-chip
                    v-if="isLatestBackup(backup)"
                    size="x-small"
                    color="success"
                    variant="tonal"
                    class="backups-card__badge"
                  >
                    {{ t('settings_labels.database.backup_latest') }}
                  </v-chip>
                </div>
                <div class="backups-card__size-row">
                  <span class="backups-card__size text-caption text-medium-emphasis">
                    {{ backupKindLabel(backup) }} · {{ formatBackupSize(backup.size) }}
                  </span>
                  <span
                    v-if="shareOf(backup) != null"
                    class="backups-card__share text-caption text-medium-emphasis"
                  >
                    {{ Math.round(shareOf(backup)!) }}%
                  </span>
                </div>
                <div
                  v-if="shareOf(backup) != null"
                  class="backups-card__bar"
                  aria-hidden="true"
                >
                  <div
                    class="backups-card__bar-fill"
                    :style="{ width: `${shareOf(backup)}%` }"
                  />
                </div>
              </div>

              <v-btn
                prepend-icon="mdi-database-refresh"
                :text="t('settings_labels.database.restore_backup')"
                color="warning"
                variant="tonal"
                rounded="pill"
                size="small"
                class="pr-3 backups-card__restore"
                @click.stop="selectOnly(backup); dialogRestoreConfirm = true"
              />
            </div>
          </div>
        </v-card-text>
      </v-card>
      <OutsideCloseHint :visible="hintVisible" />
    </v-dialog>

    <DialogConfirm
      variant="warning"
      :dialog="dialogRestoreConfirm"
      :confirm-text="t('common.restore')"
      :text="restoreConfirmText"
      @close="dialogRestoreConfirm = false"
      @confirm="restoreBackup"
    />

    <DialogConfirm
      :dialog="dialogRestoreFinished"
      :closable="false"
      :confirm-text="t('common.ok')"
      :text="restoreCompleteText"
      @close="dialogRestoreFinished = false"
      @confirm="closeRestoreFinished"
    />

    <DialogConfirm
      v-if="dialogDelete"
      variant="delete"
      :dialog="dialogDelete"
      :text="t('settings_labels.database.delete_confirm')"
      @close="dialogDelete = false"
      @delete="deleteBackups"
    />

    <v-dialog v-model="dialogImport" width="560">
      <v-card rounded="xl" class="backups-path-dialog">
        <DialogHeader
          icon="file-restore-outline"
          @close="dialogImport = false"
          :header="t('settings_labels.database.select_backup')"
          closable
          :buttons="[
            {
              icon: 'database-import',
              text: t('settings_labels.database.import_backup'),
              color: 'success',
              outlined: false,
              disabled: !filePath,
              action: importBackup,
            },
          ]"
        />

        <v-card-text class="pt-4 px-4 px-sm-6">
          <v-alert
            v-if="filePath.trim() && isFileExists === false"
            type="error"
            density="compact"
            rounded="xl"
            variant="tonal"
            class="mb-4"
          >
            {{ t('settings_labels.database.file_missing') }}
          </v-alert>

          <div class="backups-path-actions mb-4">
            <v-btn
              v-if="isElectron"
              @click="chooseFile"
              color="primary"
              rounded="pill"
              variant="flat"
              class="pr-4"
            >
              <v-icon start>mdi-file-outline</v-icon>
              {{ t('settings_labels.database.select_backup') }}
            </v-btn>
            <v-btn
              @click="showImportBrowseDialog = true"
              color="primary"
              rounded="pill"
              :variant="isElectron ? 'tonal' : 'flat'"
              class="pr-4"
            >
              <v-icon start>mdi-folder-search-outline</v-icon>
              {{ t('media.adding.browse_folders') }}
            </v-btn>
          </div>

          <v-text-field
            :model-value="filePath"
            @update:model-value="onFilePathInput"
            @blur="validateFilePath"
            :label="t('settings_labels.database.path_to_backup')"
            variant="outlined"
            rounded="lg"
            density="comfortable"
            hide-details="auto"
            autofocus
          />
        </v-card-text>
      </v-card>
    </v-dialog>

    <v-dialog v-model="dialogExport" width="560">
      <v-card rounded="xl" class="backups-path-dialog">
        <DialogHeader
          icon="folder-open-outline"
          @close="dialogExport = false"
          :header="t('settings_labels.database.select_folder')"
          closable
          :buttons="[
            {
              icon: 'database-export',
              text: t('settings_labels.database.export_backup'),
              color: 'success',
              outlined: false,
              disabled: !folderPath,
              action: exportBackup,
            },
          ]"
        />

        <v-card-text class="pt-4 px-4 px-sm-6">
          <v-alert
            v-if="folderPath.trim() && isFolderExists === false"
            type="error"
            density="compact"
            rounded="xl"
            variant="tonal"
            class="mb-4"
          >
            {{ t('settings_labels.database.folder_missing') }}
          </v-alert>

          <div class="backups-path-actions mb-4">
            <v-btn
              v-if="isElectron"
              @click="chooseDirNative"
              color="primary"
              rounded="pill"
              variant="flat"
              class="pr-4"
            >
              <v-icon start>mdi-folder-open</v-icon>
              {{ t('settings_labels.database.select_folder') }}
            </v-btn>
            <v-btn
              @click="showBrowseDialog = true"
              color="primary"
              rounded="pill"
              :variant="isElectron ? 'tonal' : 'flat'"
              class="pr-4"
            >
              <v-icon start>mdi-folder-search-outline</v-icon>
              {{ t('media.adding.browse_folders') }}
            </v-btn>
          </div>

          <v-text-field
            :model-value="folderPath"
            @update:model-value="onFolderPathInput"
            @blur="validateFolderPath"
            :label="t('settings_labels.database.path_to_folder')"
            variant="outlined"
            rounded="lg"
            density="comfortable"
            hide-details="auto"
            autofocus
          />
        </v-card-text>
      </v-card>
    </v-dialog>

    <DialogBrowseFolder
      v-model="showBrowseDialog"
      :initial-path="folderPath"
      @confirm="onBrowseConfirm"
    />

    <DialogBrowseFolder
      v-model="showImportBrowseDialog"
      :header="t('settings_labels.database.select_backup')"
      :file-extensions="['zip']"
      :confirm-text="t('common.select')"
      @confirm="onImportBrowseConfirm"
    />
  </div>
</template>

<script setup lang="ts">
import StorageSummary from './StorageSummary.vue'
import BackupCreateButton from './BackupCreateButton.vue'
import DatabasePickerEntry from './DatabasePickerEntry.vue'
import DeckSortPicker from '@/components/elements/DeckSortPicker.vue'
import {pickerOption} from '@/utils/pagePickerField'
import {ref, computed, watch, onBeforeUnmount} from 'vue'
import {backupTime, compareBackupFileNames, formatBackupAge, formatBackupExactTime} from '@/utils/backupSorting'
import {recapIntlLocale} from '@/utils/yearRecap'
import {useDisplay} from 'vuetify'
import {useI18n} from 'vue-i18n'
import {typedApi} from '@/services/typedApi'
import {isElectron as hasElectronBridge, showElectronOpenDialog} from '@/services/electronBridge'
import {useAppStore} from '@/stores/app'
import {useDialogsStore} from '@/stores/dialogs'
import {useTasksStore} from '@/stores/tasks'
import {runLibraryBackupTask} from '@/composable/libraryBackupTask'
import {useHeavyTaskLock} from '@/composable/useHeavyTaskLock'
import {useOutsideDoubleClickClose} from '@/composable/useOutsideDoubleClickClose'
import OutsideCloseHint from '@/components/elements/OutsideCloseHint.vue'
import type {BackupEntry, DatabaseEntry} from '@/types/settings'
import {getApiErrorMessage, getErrorResponseData} from '@/types/vue'

import DialogHeader from '@/components/elements/DialogHeader.vue'
import DialogConfirm from '@/components/dialogs/DialogConfirm.vue'
import DialogBrowseFolder from '@/components/dialogs/DialogBrowseFolder.vue'
import {normalizePastedFilePath} from '@/utils/filePathInput'
import {checkFileExists} from '@/services/fileService'
import {setNotification} from '@/services/notificationService'
import {reloadApplicationAfterDatabaseChange} from '@/services/configService'

defineProps<{hideActivator?: boolean}>()
const emit = defineEmits<{changed: []}>()
const databaseId = ref('')
const tasksStore = useTasksStore()
const backupLock = useHeavyTaskLock('libraryBackup')
const creatingBackup = computed(() => tasksStore.heavy.some(lease => lease.kind === 'libraryBackup'))
const busy = ref(false)
const {xs} = useDisplay()
const {t, locale} = useI18n()
const intlLocale = computed(() => recapIntlLocale(locale.value))
/** Ticks once a minute so "5 minutes ago" stays true while the dialog is open. */
const now = ref(Date.now())
const clock = setInterval(() => { now.value = Date.now() }, 60_000)
onBeforeUnmount(() => clearInterval(clock))

const dialog = ref(false)
const dialogRestoreConfirm = ref(false)
const dialogRestoreFinished = ref(false)
const dialogDelete = ref(false)
const dialogImport = ref(false)
const dialogExport = ref(false)
const showBrowseDialog = ref(false)
const showImportBrowseDialog = ref(false)

const isLoaded = ref(false)
const backups = ref<BackupEntry[]>([])
const selected = ref<BackupEntry[]>([])
const sortField = ref('date')
const sortOptions = computed(() => [
  pickerOption('date', t('settings_labels.database.backups_sort_date'), 'calendar-outline'),
  pickerOption('size', t('settings_labels.database.backups_sort_size'), 'harddisk'),
])
const sortDir = ref<'asc' | 'desc'>('desc')

const filePath = ref('')
const folderPath = ref('')
const isFileExists = ref<boolean | null>(null)
const isFolderExists = ref<boolean | null>(null)

const appStore = useAppStore()
const dialogsStore = useDialogsStore()
const {hintVisible, onClickOutside} = useOutsideDoubleClickClose({
  enabled: () => dialog.value && !busy.value && !creatingBackup.value && !dialogsStore.process.show,
  close: () => { dialog.value = false },
})
const databases = computed(() => appStore.databases as DatabaseEntry[])
const pickerDatabases = computed(() => [...databases.value].sort((a, b) => Number(b.active) - Number(a.active)))
const databaseSizes = ref<Record<string, number>>({})
const databaseBackupCounts = ref<Record<string, number>>({})
async function loadDatabaseInfo() {
  await Promise.all(databases.value.map(async ({id}) => {
    try {
      const {data} = await typedApi.getDatabaseSizes({ids: [id]})
      if (typeof data.sizes?.[id] === 'number') databaseSizes.value[id] = data.sizes[id]
      if (typeof data.backupCounts?.[id] === 'number') databaseBackupCounts.value[id] = data.backupCounts[id]
    } catch (error) {
      console.error('Failed to load database backup summary:', error)
    }
  }))
}
const selectedDatabase = computed(() => databases.value.find(item => item.id === databaseId.value))
function open(id?: string) {
  if (busy.value || dialogsStore.process.show) return
  databaseId.value = id || databases.value.find(item => item.active)?.id || ''
  dialog.value = true
  void loadDatabaseInfo()
  void getBackups()
}
defineExpose({open})
watch(databaseId, () => {
  selected.value = []
  backups.value = []
  dialogRestoreConfirm.value = false
  dialogDelete.value = false
  dialogImport.value = false
  dialogExport.value = false
  dialogRestoreFinished.value = false
  showBrowseDialog.value = false
  showImportBrowseDialog.value = false
  filePath.value = ''
  folderPath.value = ''
  if (dialog.value) void getBackups()
}, {flush: 'sync'})

const isElectron = computed(() => Boolean(appStore.isElectron) || hasElectronBridge())

const notSelected = computed(() => selected.value.length === 0)
const restoreCompleteText = computed(() => t('settings_labels.database.restore_complete'))

function backupSizeNumber(size: BackupEntry['size']): number {
  if (size == null || size === '') return 0
  const num = typeof size === 'number' ? size : Number(size)
  return Number.isFinite(num) ? num : 0
}

const totalBackupSize = computed(() =>
  backups.value.reduce((sum, backup) => sum + backupSizeNumber(backup.size), 0),
)

const restoreConfirmText = computed(() => [
  t('settings_labels.database.restore_confirm'),
  selected.value[0]?.auto ? t('settings_labels.database.restore_auto_note') : '',
  !selected.value[0]?.auto && selected.value[0]?.databaseOnly ? t('settings_labels.database.restore_db_only_note') : '',
  selectedDatabase.value?.name || '',
].filter(Boolean).join('\n'))

/** "Latest" marks the newest backup the user made; automatic copies are labelled on their own. */
const latestBackupDate = computed(() => {
  let latest: BackupEntry | null = null
  for (const backup of backups.value) {
    if (backup.auto) continue
    if (!latest || compareBackupFileNames(backup, latest) > 0) {
      latest = backup
    }
  }
  return latest?.date || null
})

const sortedBackups = computed(() => {
  const list = [...backups.value]
  const direction = sortDir.value === 'asc' ? 1 : -1
  list.sort((a, b) => {
    if (sortField.value === 'size') {
      const sizeDiff = backupSizeNumber(a.size) - backupSizeNumber(b.size)
      if (sizeDiff !== 0) return sizeDiff * direction
      return compareBackupFileNames(a, b) * direction
    }
    const dateDiff = compareBackupFileNames(a, b)
    if (dateDiff !== 0) return dateDiff * direction
    return (backupSizeNumber(a.size) - backupSizeNumber(b.size)) * direction
  })
  return list
})

function isLatestBackup(backup: BackupEntry) {
  return Boolean(latestBackupDate.value) && backup.date === latestBackupDate.value
}

function toggleSortDir() {
  sortDir.value = sortDir.value === 'desc' ? 'asc' : 'desc'
}

function shareOf(backup: BackupEntry): number | null {
  const total = totalBackupSize.value
  const size = backupSizeNumber(backup.size)
  if (total <= 0 || size <= 0) return null
  return Math.max(0, Math.min(100, (size / total) * 100))
}

const onFilePathInput = (value: string) => {
  filePath.value = normalizePastedFilePath(value) as string
  isFileExists.value = null
}

const onFolderPathInput = (value: string) => {
  folderPath.value = normalizePastedFilePath(value) as string
  isFolderExists.value = null
}

const validateFilePath = async () => {
  const path = normalizePastedFilePath(filePath.value) as string
  filePath.value = path
  if (!path) {
    isFileExists.value = null
    return
  }
  isFileExists.value = await checkFileExists(path)
}

const validateFolderPath = async () => {
  const path = normalizePastedFilePath(folderPath.value) as string
  folderPath.value = path
  if (!path) {
    isFolderExists.value = null
    return
  }
  isFolderExists.value = await checkFileExists(path)
}

let loadVersion = 0
async function getBackups() {
  const version = ++loadVersion
  isLoaded.value = false
  try {
    const {data} = await typedApi.getBackups(databaseId.value)
    if (version !== loadVersion) return
    backups.value = data || []
    databaseBackupCounts.value[databaseId.value] = backups.value.length
  } catch (error) {
    if (version !== loadVersion) return
    setNotification({type: 'error', text: getApiErrorMessage(error, t('common.error'))})
    backups.value = []
  }
  isLoaded.value = true
  selected.value = []
}

function isBackupSelected(backup: BackupEntry) {
  return selected.value.some((entry) => entry.date === backup.date)
}

function toggleBackup(backup: BackupEntry) {
  if (isBackupSelected(backup)) {
    selected.value = selected.value.filter((entry) => entry.date !== backup.date)
    return
  }
  selected.value = [...selected.value, backup]
}

function selectOnly(backup: BackupEntry) {
  selected.value = [backup]
}

/** "2 hours ago"; a backup with a name of unknown shape keeps its name. */
function backupTitle(backup: BackupEntry) {
  const time = backupTime(backup)
  if (time === null) return String(backup.name || backup.date || '').replace(/\.zip$/i, '')
  return formatBackupAge(time, now.value, intlLocale.value)
}

function backupExactTime(backup: BackupEntry) {
  const time = backupTime(backup)
  return time === null ? '' : formatBackupExactTime(time, intlLocale.value)
}

const SNAPSHOT_REASON_KEYS: Record<string, string> = {
  scheduled: 'backup_kind_scheduled',
  purge: 'backup_kind_purge',
  merge: 'backup_kind_merge',
  restore: 'backup_kind_restore',
  reset: 'backup_kind_reset',
  import: 'backup_kind_import',
}

/** What the backup holds and why it was made, in words. */
function backupKindLabel(backup: BackupEntry) {
  if (!backup.auto) {
    return backup.databaseOnly
      ? t('settings_labels.database.backup_kind_manual_db_only')
      : t('settings_labels.database.backup_kind_manual')
  }
  const key = backup.kind === 'pre-upgrade'
    ? 'backup_kind_pre_upgrade'
    : SNAPSHOT_REASON_KEYS[backup.reason || ''] || 'backup_kind_scheduled'
  return `${t(`settings_labels.database.${key}`)} · ${t('settings_labels.database.backup_db_only')}`
}

function formatBackupSize(size: BackupEntry['size']) {
  if (size == null || size === '') return '—'
  const num = typeof size === 'number' ? size : Number(size)
  if (!Number.isFinite(num)) return String(size)
  return t('settings_labels.database.backup_size_mb', {size: num.toFixed(2)})
}

async function createBackup(databaseOnly = false) {
  const id = databaseId.value
  const created = await runLibraryBackupTask({
    databaseId: id,
    name: selectedDatabase.value?.name || id,
    t,
    databaseOnly,
  })
  if (!created) return
  await getBackups()
  void loadDatabaseInfo()
  emit('changed')
}

async function deleteBackups() {
  dialogsStore.process.show = true
  try {
    for (const i of selected.value) {
      await typedApi.deleteBackup({name: i.date}, databaseId.value)
    }
    await getBackups()
    void loadDatabaseInfo()
    emit('changed')
  } catch (error) {
    setNotification({type: 'error', text: getApiErrorMessage(error, t('common.error'))})
  } finally { dialogsStore.process.show = false }
}

async function restoreBackup() {
  dialogsStore.process.show = true
  try {
    await typedApi.restoreBackup({
      name: selected.value[0].date,
    }, databaseId.value)
    if (selectedDatabase.value?.active) await reloadApplicationAfterDatabaseChange()
    dialogRestoreFinished.value = true
  } catch (error) {
    console.error('Failed to restore backup:', error)
    setNotification({
      type: 'error',
      title: t('settings_labels.database.restore_backup'),
      text: getErrorResponseData<{code?: string}>(error)?.code === 'library_busy'
        ? t('settings_labels.database.restore_busy')
        : getErrorResponseData<{code?: string}>(error)?.code === 'library_restoring'
          ? t('settings_labels.database.restore_in_progress')
          : getApiErrorMessage(error, t('settings_labels.database.restore_backup')),
    })
  } finally {
    dialogsStore.process.show = false
  }
}

function closeRestoreFinished() {
  dialogRestoreFinished.value = false
}

async function importBackup() {
  if (busy.value) return
  busy.value = true
  try { await importBackupForDatabase() } finally { busy.value = false }
}

async function importBackupForDatabase() {
  const path = normalizePastedFilePath(filePath.value) as string
  filePath.value = path
  if (!path) return

  isFileExists.value = await checkFileExists(path)
  if (isFileExists.value === false) return

  setNotification({
    type: 'info',
    title: t('settings_labels.database.import_backup'),
    text: t('settings_labels.database.import_backup_started'),
  })

  try {
    await typedApi.importBackup({path}, databaseId.value)
    void loadDatabaseInfo()
    emit('changed')
    await getBackups()
    dialogImport.value = false
    filePath.value = ''
    setNotification({
      type: 'success',
      title: t('settings_labels.database.import_backup'),
      text: t('settings_labels.database.import_backup_success'),
    })
  } catch (error) {
    console.error('Import backup failed:', error)
    const responseData = getErrorResponseData<{message?: string} | string>(error)
    const message = (typeof responseData === 'object' ? responseData?.message : responseData)
      || t('settings_labels.database.failed_import_backup')
    setNotification({
      type: 'error',
      title: t('settings_labels.database.import_backup'),
      text: message,
    })
  }
}

async function exportBackup() {
  if (busy.value) return
  busy.value = true
  try { await exportBackupForDatabase() } finally { busy.value = false }
}

async function exportBackupForDatabase() {
  const path = normalizePastedFilePath(folderPath.value) as string
  folderPath.value = path
  if (!path) return

  isFolderExists.value = await checkFileExists(path)
  if (isFolderExists.value === false) return

  dialogExport.value = false
  dialogsStore.process.show = true

  try {
    for (const i of selected.value) {
      await typedApi.exportBackup({
        archive: i.date,
        path,
      }, databaseId.value)
    }
  } catch (error) {
    console.error('Export backup failed:', error)
    setNotification({
      text: getErrorResponseData<{message?: string}>(error)?.message
        || t('settings_labels.database.failed_export_backup'),
      type: 'error',
    })
  }

  dialogsStore.process.show = false
  selected.value = []
  folderPath.value = ''
  await getBackups()
}

function onBrowseConfirm(paths: string[]) {
  const next = paths[0]
  if (!next) return
  folderPath.value = next
  isFolderExists.value = true
}

function onImportBrowseConfirm(paths: string[]) {
  const next = paths[0]
  if (!next) return
  filePath.value = next
  isFileExists.value = true
}

function notifyPickerUnavailable() {
  setNotification({
    type: 'warning',
    text: t('settings_labels.database.native_picker_unavailable'),
  })
}

async function chooseDirNative() {
  try {
    const res = await showElectronOpenDialog(['openDirectory'])
    if (!res) {
      notifyPickerUnavailable()
      return
    }
    if (res.error) {
      setNotification({
        type: 'error',
        text: res.message || t('settings_labels.database.native_picker_unavailable'),
      })
      return
    }
    if (res.filePaths?.length) {
      folderPath.value = res.filePaths[0]
      isFolderExists.value = true
    }
  } catch (error) {
    console.error('Native folder picker failed:', error)
    notifyPickerUnavailable()
  }
}

async function chooseFile() {
  try {
    const res = await showElectronOpenDialog({
      properties: ['openFile'],
      filters: [{name: 'ZIP', extensions: ['zip']}],
    })
    if (!res) {
      notifyPickerUnavailable()
      return
    }
    if (res.error) {
      setNotification({
        type: 'error',
        text: res.message || t('settings_labels.database.native_picker_unavailable'),
      })
      return
    }
    if (res.filePaths?.length) {
      filePath.value = res.filePaths[0]
      isFileExists.value = true
    }
  } catch (error) {
    console.error('Native file picker failed:', error)
    notifyPickerUnavailable()
  }
}
</script>

<style scoped>
.backups-dialog {
  overflow: hidden;
  background:
    radial-gradient(120% 90% at 0% 0%, rgba(var(--v-theme-primary), 0.1), transparent 52%),
    radial-gradient(90% 70% at 100% 0%, rgba(var(--v-theme-success), 0.06), transparent 48%),
    rgb(var(--v-theme-surface));
}

.backups-database-picker :deep(.v-select__selection) {
  width: 100%;
  max-width: 100%;
}

.backups-database-picker__item--alternate {
  background-color: rgba(var(--v-theme-on-surface), .035);
}

.backups-dialog__hint {
  line-height: 1.45;
  max-width: 42rem;
}

.backups-dialog__controls {
  flex: 0 0 auto;
  overflow: visible;
}

.backups-dialog__list {
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior-y: contain;
  scrollbar-gutter: stable;
}

.backups-toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px 12px;
}

.backups-toolbar__group {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  padding: 5px;
  border-radius: 999px;
  background: rgba(var(--v-theme-on-surface), 0.04);
  border: 1px solid rgba(var(--v-theme-on-surface), 0.06);
  margin-left: auto;
}

.backups-list-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px 12px;
}

.backups-list-bar__meta {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-right: auto;
  min-width: 0;
}

.backups-list-bar__selected {
  color: rgb(var(--v-theme-primary));
  font-weight: 600;
}

.backups-empty {
  border-radius: 22px;
  border: 1px dashed rgba(var(--v-theme-on-surface), 0.14);
  background:
    radial-gradient(80% 120% at 50% 0%, rgba(var(--v-theme-primary), 0.08), transparent 65%),
    rgba(var(--v-theme-on-surface), 0.02);
}

.backups-empty__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 56px;
  height: 56px;
  border-radius: 18px;
  color: rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), 0.12);
}

.backups-list {
  display: grid;
  gap: 10px;
}

.backups-card {
  display: flex;
  align-items: center;
  gap: 12px;
  width: 100%;
  padding: 12px 12px 12px 10px;
  text-align: left;
  cursor: pointer;
  border-radius: 18px;
  border: 1px solid rgba(var(--v-theme-on-surface), 0.08);
  background: rgba(var(--v-theme-surface), 0.72);
  box-shadow: 0 1px 0 rgba(var(--v-theme-on-surface), 0.03);
  transition:
    background-color 0.18s ease,
    border-color 0.18s ease,
    box-shadow 0.18s ease,
    transform 0.18s ease;
}

.backups-card:hover {
  border-color: rgba(var(--v-theme-primary), 0.22);
  background: rgba(var(--v-theme-primary), 0.04);
  box-shadow: 0 8px 24px rgba(var(--v-theme-on-surface), 0.06);
  transform: translateY(-1px);
}

.backups-card--selected {
  border-color: rgba(var(--v-theme-primary), 0.42);
  background: rgba(var(--v-theme-primary), 0.08);
  box-shadow: 0 0 0 1px rgba(var(--v-theme-primary), 0.18);
}

.backups-card--latest:not(.backups-card--selected) {
  border-color: rgba(var(--v-theme-success), 0.22);
}

.backups-card__check {
  flex: 0 0 22px;
  width: 22px;
  height: 22px;
  border-radius: 7px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: 1.5px solid rgba(var(--v-theme-on-surface), 0.22);
  background: rgba(var(--v-theme-surface), 0.9);
  color: #fff;
  transition: background-color 0.15s ease, border-color 0.15s ease;
}

.backups-card__check--on {
  border-color: rgb(var(--v-theme-primary));
  background: rgb(var(--v-theme-primary));
}

.backups-card__icon {
  flex: 0 0 40px;
  width: 40px;
  height: 40px;
  border-radius: 13px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), 0.1);
}

.backups-card--latest .backups-card__icon {
  color: rgb(var(--v-theme-success));
  background: rgba(var(--v-theme-success), 0.12);
}

.backups-card__meta {
  flex: 1 1 auto;
  min-width: 0;
}

.backups-card__title-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px 8px;
  min-width: 0;
}

.backups-card__title {
  font-size: 0.9375rem;
  font-weight: 650;
  line-height: 1.3;
  letter-spacing: -0.01em;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.backups-card__badge {
  flex: 0 0 auto;
}

.backups-card__date {
  font-variant-numeric: tabular-nums;
}

.backups-card__size-row {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 10px;
  margin-top: 2px;
}

.backups-card__size,
.backups-card__share {
  font-variant-numeric: tabular-nums;
}

.backups-card__bar {
  margin-top: 8px;
  height: 5px;
  border-radius: 999px;
  overflow: hidden;
  background: rgba(var(--v-theme-on-surface), 0.08);
}

.backups-card__bar-fill {
  height: 100%;
  border-radius: inherit;
  background: linear-gradient(
    90deg,
    rgba(var(--v-theme-primary), 0.55),
    rgba(var(--v-theme-primary), 0.9)
  );
  transition: width 0.35s ease;
}

.backups-card--latest .backups-card__bar-fill {
  background: linear-gradient(
    90deg,
    rgba(var(--v-theme-success), 0.55),
    rgba(var(--v-theme-success), 0.9)
  );
}

.backups-card__restore {
  flex: 0 0 auto;
}

@media (max-width: 600px) {
  .backups-card {
    flex-wrap: wrap;
  }

  .backups-card__restore {
    width: 100%;
    margin-left: 34px;
  }

  .backups-toolbar__group {
    margin-left: 0;
  }
}

.backups-path-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.backups-path-dialog {
  background:
    radial-gradient(100% 70% at 100% 0%, rgba(var(--v-theme-primary), 0.07), transparent 50%),
    rgb(var(--v-theme-surface));
}
</style>
