<template>
  <div class="databases mx-4">
    <settings-category-divider
      :title="t('settings.groups.storage')"
      icon="database-outline"
    />

    <p class="databases__hint text-caption text-medium-emphasis mb-4">
      {{ t('settings_labels.database.databases_hint') }}
    </p>

    <div class="databases__toolbar mb-4">
      <v-btn
        id="database_add"
        color="success"
        rounded="pill"
        variant="flat"
        class="pr-4"
        @click="openAdd"
      >
        <v-icon icon="mdi-plus" start/>
        {{ t('settings_labels.database.add_new_database') }}
      </v-btn>

      <BackupCreateButton
        v-if="activeDatabase"
        variant="tonal"
        :loading="creatingBackup"
        :disabled="backupLock.blocked.value"
        @create="createActiveBackup(activeDatabase, $event)"
      >
        <v-btn
          id="database_create_backup"
          color="success"
          rounded="pill"
          variant="tonal"
          class="databases__backup-btn pr-4"
          :loading="creatingBackup"
          :disabled="backupLock.blocked.value"
          v-tooltip:top="{text: backupLock.blockedHint.value, disabled: creatingBackup || !backupLock.blocked.value}"
          @click="createActiveBackup(activeDatabase)"
        >
          <v-icon :icon="backupJustCreated ? 'mdi-check' : 'mdi-content-save-plus-outline'" start/>
          {{ backupJustCreated
            ? t('settings_labels.database.backup_created')
            : t('settings_labels.database.create_backup_now') }}
        </v-btn>
      </BackupCreateButton>

      <v-btn
        v-if="databases.length"
        id="database_backups"
        color="primary"
        rounded="pill"
        variant="tonal"
        prepend-icon="mdi-backup-restore"
        @click="backupsDialog?.open()"
      >
        {{ t('settings_labels.database.manage_backups') }}
      </v-btn>
    </div>

    <div
      v-if="databases.length > 1"
      class="databases__list-bar mb-4"
    >
      <StorageSummary
        class="databases__summary"
        :count="databases.length"
        :size="formatTotalSize"
        :label="t('settings.groups.storage')"
        icon="mdi-database-outline"
      />

      <div class="databases__sort">
        <DeckSortPicker
          v-model="databaseSort"
          :items="databaseSortOptions"
          :direction="databaseSortDirection"
          @toggle-direction="databaseSortDirection = databaseSortDirection === 'asc' ? 'desc' : 'asc'"
        />
      </div>
    </div>

    <div class="databases__list">
      <div
        v-for="item in sortedDatabases"
        :key="item.id"
        class="databases-card"
        :class="{
          'databases-card--active': item.active,
          'databases-card--clickable': !item.active,
        }"
        role="button"
        :tabindex="item.active ? -1 : 0"
        @click="openActivate(item)"
        @keydown.enter.prevent="openActivate(item)"
        @keydown.space.prevent="openActivate(item)"
      >
        <div class="databases-card__icon" aria-hidden="true">
          <v-icon size="20" :icon="`mdi-${item.icon || DEFAULT_DB_ICON}`"/>
        </div>

        <div class="databases-card__meta">
          <div class="databases-card__title-row">
            <span class="databases-card__title">{{ item.name }}</span>
            <v-chip
              v-if="item.active"
              color="success"
              size="x-small"
              variant="tonal"
              class="databases-card__badge"
            >
              {{ t('common.active') }}
            </v-chip>
          </div>

          <div class="databases-card__stats">
            <span
              v-tooltip:top="formatBackupExactTime(item.createdAt, intlLocale)"
              class="databases-card__stat"
            >
              <v-icon icon="mdi-calendar-outline" size="14" class="mr-1"/>
              {{ t('settings_labels.database.created') }}
              {{ formatBackupAge(item.createdAt, now, intlLocale) }}
            </span>
            <span class="databases-card__stat databases-card__stat--mono">
              ID {{ item.id }}
            </span>
            <span class="databases-card__stat databases-card__stat--strong">
              <v-icon icon="mdi-harddisk" size="14" class="mr-1"/>
              {{ formatDbSize(item.id) }}
            </span>
            <span
              class="databases-card__stat"
              v-tooltip:top="t('settings_labels.database.backups_button')"
              :aria-label="`${t('settings_labels.database.backups_button')}: ${backupCountOf(item.id) ?? '…'}`"
            >
              <v-icon icon="mdi-archive-outline" size="14" class="mr-1"/>
              {{ backupCountOf(item.id) ?? '…' }}
            </span>
            <span v-if="backupCountOf(item.id) === 0" class="databases-card__stat">
              {{ t('settings_labels.database.no_backups') }}
            </span>
            <span
              v-else-if="lastBackupOf(item.id)"
              v-tooltip:top="lastBackupOf(item.id)?.exact"
              class="databases-card__stat"
            >
              {{ lastBackupOf(item.id)?.text }}
            </span>
            <v-btn
              v-if="reclaimableOf(item.id)"
              v-tooltip:top="t('settings_labels.database.compact_database_hint')"
              class="databases-card__compact"
              size="x-small"
              rounded="pill"
              variant="tonal"
              color="primary"
              prepend-icon="mdi-arrow-collapse-vertical"
              :disabled="compactingId !== null"
              :loading="compactingId === item.id"
              @click.stop="confirmCompact(item)"
              @keydown.stop
            >
              {{ t('settings_labels.database.compact_database', {size: getReadableFileSize(reclaimableOf(item.id))}) }}
            </v-btn>
          </div>

          <div
            v-if="shareOf(item.id) != null"
            class="databases-card__bar"
            aria-hidden="true"
          >
            <div
              class="databases-card__bar-fill"
              :style="{ width: `${shareOf(item.id)}%` }"
            />
          </div>
        </div>

        <div class="databases-card__actions" @click.stop @keydown.stop>
          <div class="databases-card__action-group">
            <v-btn
              v-if="item.active"
              icon
              variant="text"
              size="small"
              rounded="pill"
              :aria-label="t('settings_labels.database.manage_backups')"
              v-tooltip:top="t('settings_labels.database.manage_backups')"
              @click="backupsDialog?.open(item.id)"
            >
              <v-icon icon="mdi-backup-restore" size="18"/>
            </v-btn>
            <v-btn
              v-if="!item.active"
              icon
              variant="text"
              size="small"
              rounded="pill"
              :aria-label="t('settings_labels.database.import_into_active')"
              v-tooltip:top="t('settings_labels.database.import_into_active')"
              @click="confirmImportIntoActive(item)"
            >
              <v-icon icon="mdi-database-import-outline" size="18"/>
            </v-btn>
            <v-btn
              icon
              variant="text"
              size="small"
              rounded="pill"
              :aria-label="t('settings_labels.database.duplicate_database')"
              v-tooltip:top="t('settings_labels.database.duplicate_database')"
              @click="openDuplicate(item)"
            >
              <v-icon icon="mdi-content-copy" size="18"/>
            </v-btn>
            <v-btn
              icon
              variant="text"
              size="small"
              rounded="pill"
              :aria-label="t('common.edit')"
              v-tooltip:top="t('common.edit')"
              @click="openEdit(item)"
            >
              <v-icon icon="mdi-pencil" size="18"/>
            </v-btn>
            <v-btn
              v-if="!item.active"
              icon
              variant="text"
              size="small"
              rounded="pill"
              color="error"
              :aria-label="t('common.remove')"
              v-tooltip:top="t('common.remove')"
              @click="confirmRemoving(item)"
            >
              <v-icon icon="mdi-delete-outline" size="18"/>
            </v-btn>
          </div>

        </div>
      </div>
    </div>

    <SettingsBackups ref="backupsDialog" hide-activator @changed="loadDatabaseSizes"/>

    <!-- Add / Edit dialog -->
    <v-dialog v-model="dialogDb" max-width="600">
      <v-card rounded="xl">
        <DialogHeader
          icon="database-edit-outline"
          :header="headerText"
          :buttons="buttons"
          closable
          @close="dialogDb = false"
        />

        <v-card-text>
          <v-form ref="formRef" v-model="valid">
            <v-text-field
              v-model="dbName"
              :label="t('common.name')"
              autofocus
              :rules="[v => { const r = validateName(v); return r === true || t(r) }]"
            />

            <v-switch
              v-if="dialogMode === 'add'"
              v-model="createStarterMeta"
              color="primary"
              hide-details
              class="mb-2"
              :label="t('settings_labels.database.create_starter_meta')"
            />
            <p
              v-if="dialogMode === 'add'"
              class="text-caption text-medium-emphasis mb-4"
            >
              {{ t('settings_labels.database.create_starter_meta_hint') }}
            </p>

            <v-switch
              v-if="dialogMode === 'duplicate'"
              v-model="includeGeneratedCache"
              color="primary"
              hide-details
              class="mb-4"
              :label="t('settings_labels.database.copy_generated_cache')"
            />
            <p
              v-if="dialogMode === 'duplicate'"
              class="text-caption text-medium-emphasis mb-4"
            >
              {{ t('settings_labels.database.copy_generated_cache_hint') }}
            </p>

            <DialogIcons
              :icon="dbIcon"
              @apply="changeIcon"
            />
          </v-form>
        </v-card-text>
      </v-card>
    </v-dialog>

    <!-- Activate confirm -->
    <DialogConfirm
      v-if="dialogActivateConfirm"
      :dialog="dialogActivateConfirm"
      :confirm-text="t('actions.activate')"
      :text="activateConfirmText"
      @close="dialogActivateConfirm = false"
      @confirm="activateDb"
    />
  </div>
</template>

<script setup lang="ts">
import {ref, computed, watch, onMounted, onBeforeUnmount, defineAsyncComponent} from 'vue'
import {useI18n} from 'vue-i18n'
import {typedApi} from '@/services/typedApi'
import {useAppStore} from '@/stores/app'
import {useProFeatureGate} from '@/composable/useProFeatureGate'
import {useDialogsStore} from '@/stores/dialogs'
import {useTasksStore} from '@/stores/tasks'
import type { DatabaseEntry } from '@/types/settings'
import type { LatestBackup } from '@shared/api/responses'
import type {VFormInstance} from '@/types/vue'
import {getApiErrorMessage, getErrorResponseData} from '@/types/vue'

import StorageSummary from './StorageSummary.vue'
import SettingsBackups from './SettingsBackups.vue'
import BackupCreateButton from './BackupCreateButton.vue'
const backupsDialog = ref<InstanceType<typeof SettingsBackups> | null>(null)

import SettingsCategoryDivider from '@/components/ui/SettingsCategoryDivider.vue'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import DialogConfirm from '@/components/dialogs/DialogConfirm.vue'
const DialogIcons = defineAsyncComponent(() => import('@/components/dialogs/DialogIcons.vue'))
import {updateConfig, reloadApplicationAfterDatabaseChange} from '@/services/configService'
import {ensureStarterMeta} from '@/services/ensureStarterMeta'
import {setNotification} from '@/services/notificationService'
import {runLibraryBackupTask} from '@/composable/libraryBackupTask'
import DeckSortPicker from '@/components/elements/DeckSortPicker.vue'
import {pickerOption} from '@/utils/pagePickerField'
import {sortDatabases} from '@/utils/sortDatabases'
import {formatBackupAge, formatBackupExactTime} from '@/utils/backupSorting'
import {recapIntlLocale} from '@/utils/yearRecap'
import {useHeavyTaskLock} from '@/composable/useHeavyTaskLock'
import {
  getReadableFileSize,
  validateName,
} from '@/services/formatUtils'

interface DialogHeaderButton {
  icon?: string
  text?: string
  color?: string
  action?: () => void | Promise<void>
}

const DEFAULT_DB_ICON = 'database-outline'

/* stores */
const store = useAppStore()
const proGate = useProFeatureGate()
const dialogsStore = useDialogsStore()
const tasksStore = useTasksStore()
const {t, locale} = useI18n()
const intlLocale = computed(() => recapIntlLocale(locale.value))
const now = ref(Date.now())
const clock = setInterval(() => { now.value = Date.now() }, 60_000)

/* state */
const dbName = ref('')
const dbIcon = ref(DEFAULT_DB_ICON)
const db = ref<DatabaseEntry | null>(null)
const valid = ref(false)
const dialogMode = ref<'add' | 'edit' | 'duplicate'>('add')
const includeGeneratedCache = ref(true)
const createStarterMeta = ref(true)
/** Set when a newly added DB opted into starter meta; applied on first activate. */
const pendingStarterMetaDbId = ref<string | null>(null)

const dialogDb = ref(false)
const dialogActivateConfirm = ref(false)

const headerText = ref('')
const buttons = ref<DialogHeaderButton[]>([])

const formRef = ref<VFormInstance>(null)
const dbSizes = ref<Record<string, number>>({})
const dbBackupCounts = ref<Record<string, number>>({})
const dbLatestBackups = ref<Record<string, LatestBackup | undefined>>({})
const databaseSort = ref('date')
const databaseSortDirection = ref<'asc' | 'desc'>('desc')
const databaseSortOptions = computed(() => [
  pickerOption('name', t('common.name'), 'sort-alphabetical-ascending'),
  pickerOption('date', t('settings_labels.database.created'), 'calendar-outline'),
  pickerOption('size', t('settings_labels.database.backups_sort_size'), 'harddisk'),
])
const sortedDatabases = computed(() => sortDatabases(
  databases.value, databaseSort.value, databaseSortDirection.value, dbSizes.value, locale.value,
))
/** Unused space inside each library database, from the size request. */
const dbReclaimable = ref<Record<string, number>>({})
const compactingId = ref<string | null>(null)
/** Below this, compacting is not worth offering. */
const COMPACT_OFFER_MIN_BYTES = 32 * 1024 * 1024
const backupLock = useHeavyTaskLock('libraryBackup')
/** This window is writing a backup (kept across leaving and reopening Settings). */
const creatingBackup = computed(() => tasksStore.heavy.some(lease => lease.kind === 'libraryBackup'))
const backupJustCreated = ref(false)
let backupDoneTimer: ReturnType<typeof setTimeout> | null = null

function getConfigDatabases(): DatabaseEntry[] {
  return (store.config.databases as DatabaseEntry[] | undefined) ?? []
}

function setConfigDatabases(databases: DatabaseEntry[]) {
  store.config.databases = databases
}

/* computed */
const databases = computed({
  get: () => [...(store.databases as DatabaseEntry[])].sort((a, b) => {
    return Number(b.active) - Number(a.active)
  }),
  set: v => (store.databases = v),
})

const activeDatabase = computed(() => databases.value.find(item => item.active) ?? null)

const activateConfirmText = computed(() => t('actions.activate_database', {
  name: db.value?.name || '',
}))

const totalSize = computed(() => {
  const values = databases.value
    .map((item) => dbSizes.value[item.id])
    .filter((value): value is number => typeof value === 'number')
  if (!values.length) return null
  return values.reduce((sum, value) => sum + value, 0)
})

const formatTotalSize = computed(() => {
  if (totalSize.value == null) return '…'
  return getReadableFileSize(totalSize.value)
})

async function loadDatabaseSizes() {
  const ids = databases.value.map(item => item.id)
  if (!ids.length) {
    dbSizes.value = {}
    dbBackupCounts.value = {}
    return
  }

  // Drop sizes for removed DBs; keep cached values for the rest so the UI
  // does not flash "…" while a huge library is still measuring.
  const idSet = new Set(ids)
  dbSizes.value = Object.fromEntries(
    Object.entries(dbSizes.value).filter(([id]) => idSet.has(id)),
  )
  dbBackupCounts.value = Object.fromEntries(
    Object.entries(dbBackupCounts.value).filter(([id]) => idSet.has(id)),
  )

  // Measure each DB independently so small ones paint before the largest finishes.
  await Promise.all(ids.map(async (id) => {
    try {
      const {data} = await typedApi.getDatabaseSizes({ids: [id]})
      const size = data.sizes?.[id]
      if (typeof size === 'number') {
        dbSizes.value = {...dbSizes.value, [id]: size}
      }
      dbLatestBackups.value = {...dbLatestBackups.value, [id]: data.latestBackups?.[id]}
      dbReclaimable.value = {...dbReclaimable.value, [id]: data.reclaimable?.[id] ?? 0}
      // Older servers may omit backupCounts — fall back to 0 once sizes are known.
      dbBackupCounts.value = {
        ...dbBackupCounts.value,
        [id]: data.backupCounts?.[id] ?? 0,
      }
    } catch (error) {
      console.error('Error loading database size:', id, error)
    }
  }))
}

function formatDbSize(id: string) {
  const size = dbSizes.value[id]
  if (size == null) return '…'
  return getReadableFileSize(size)
}

function reclaimableOf(id: string): number {
  const bytes = dbReclaimable.value[id] ?? 0
  return bytes >= COMPACT_OFFER_MIN_BYTES ? bytes : 0
}

function confirmCompact(item: DatabaseEntry) {
  if (compactingId.value) return
  dialogsStore.confirm.variant = 'confirm'
  dialogsStore.confirm.checkBox = false
  dialogsStore.confirm.checkBox2 = false
  dialogsStore.confirm.checkBoxText = ''
  dialogsStore.confirm.checkBox2Text = ''
  dialogsStore.confirm.checkBox2RequiresPrimary = false
  dialogsStore.confirm.confirmText = t('settings_labels.database.compact_action')
  dialogsStore.confirm.text = t('settings_labels.database.compact_database_confirm', {
    name: item.name,
    size: getReadableFileSize(reclaimableOf(item.id)),
  })
  dialogsStore.confirm.show = true
  dialogsStore.confirm.action = async () => {
    await compactDatabase(item)
  }
}

const COMPACT_ERROR_KEYS: Record<string, string> = {
  not_enough_space: 'compact_database_no_space',
  library_busy: 'compact_database_busy',
  library_importing: 'compact_database_busy',
  library_restoring: 'compact_database_busy',
  library_compacting: 'compact_database_busy',
}

async function compactDatabase(item: DatabaseEntry) {
  compactingId.value = item.id
  dialogsStore.process.show = true
  dialogsStore.process.text = t('settings_labels.database.compact_database_progress')
  try {
    const {data} = await typedApi.compactDatabase({id: item.id})
    setNotification({
      type: 'success',
      text: t('settings_labels.database.compact_database_done', {
        before: getReadableFileSize(data.before),
        after: getReadableFileSize(data.after),
      }),
    })
  } catch (error) {
    const code = getErrorResponseData<{code?: string}>(error)?.code
    const key = code ? COMPACT_ERROR_KEYS[code] : undefined
    setNotification({
      type: 'error',
      text: key ? t(`settings_labels.database.${key}`) : getApiErrorMessage(error, t('common.error')),
    })
  } finally {
    compactingId.value = null
    dialogsStore.process.show = false
    dialogsStore.process.text = null
    void loadDatabaseSizes()
  }
}

function backupCountOf(id: string): number | null {
  if (!(id in dbBackupCounts.value)) return null
  return dbBackupCounts.value[id] ?? 0
}

/** Automatic copies hold no pictures, so a fresh one is not passed off as a full backup. */
function lastBackupOf(id: string): {text: string; exact: string} | null {
  const latest = dbLatestBackups.value[id]
  const time = Date.parse(latest?.createdAt ?? '')
  if (!latest || !Number.isFinite(time)) return null
  const text = t('settings_labels.database.last_backup', {age: formatBackupAge(time, now.value, intlLocale.value)})
  return {
    text: latest.auto ? `${text} · ${t('settings_labels.database.backup_db_only')}` : text,
    exact: formatBackupExactTime(time, intlLocale.value),
  }
}

function shareOf(id: string): number | null {
  const total = totalSize.value
  const size = dbSizes.value[id]
  if (total == null || total <= 0 || size == null) return null
  return Math.max(0, Math.min(100, (size / total) * 100))
}

/* actions */
async function createActiveBackup(item: DatabaseEntry, databaseOnly = false) {
  if (backupLock.blocked.value) return
  backupJustCreated.value = false
  const created = await runLibraryBackupTask({databaseId: item.id, name: item.name, t, databaseOnly})
  if (!created) return
  // Bump the counter right away; the size refresh below confirms it.
  dbBackupCounts.value = {
    ...dbBackupCounts.value,
    [item.id]: (dbBackupCounts.value[item.id] ?? 0) + 1,
  }
  backupJustCreated.value = true
  if (backupDoneTimer) clearTimeout(backupDoneTimer)
  backupDoneTimer = setTimeout(() => { backupJustCreated.value = false }, 2500)
  void loadDatabaseSizes()
}

function openAdd() {
  // The first library is free; a second one is a Pro feature.
  if (databases.value.length >= 1 && !proGate.requirePro('multi_library')) return
  db.value = null
  dialogMode.value = 'add'
  dbName.value = ''
  dbIcon.value = DEFAULT_DB_ICON
  includeGeneratedCache.value = true
  createStarterMeta.value = true
  headerText.value = t('settings_labels.database.adding_database')
  buttons.value = [
    {
      icon: 'plus',
      text: t('common.add'),
      color: 'success',
      action: addDb,
    },
  ]
  dialogDb.value = true
}

function openEdit(item: DatabaseEntry) {
  dialogMode.value = 'edit'
  db.value = item
  dbName.value = item.name
  dbIcon.value = item.icon || DEFAULT_DB_ICON
  includeGeneratedCache.value = true
  headerText.value = t('settings_labels.database.editing_database')
  buttons.value = [
    {
      icon: 'content-save',
      text: t('common.save'),
      color: 'success',
      action: updateDb,
    },
  ]
  dialogDb.value = true
}

function openDuplicate(item: DatabaseEntry) {
  dialogMode.value = 'duplicate'
  db.value = item
  dbName.value = `${item.name} (copy)`
  dbIcon.value = item.icon || DEFAULT_DB_ICON
  includeGeneratedCache.value = true
  headerText.value = t('settings_labels.database.duplicating_database')
  buttons.value = [
    {
      icon: 'content-copy',
      text: t('settings_labels.database.duplicate_database'),
      color: 'success',
      action: duplicateDb,
    },
  ]
  dialogDb.value = true
}

function openActivate(item: DatabaseEntry) {
  if (item.active) return
  db.value = item
  dialogActivateConfirm.value = true
}

async function confirmImportIntoActive(item: DatabaseEntry) {
  if (item.active) return

  dialogsStore.confirm.variant = 'warning'
  dialogsStore.confirm.checkBox = false
  dialogsStore.confirm.checkBox2 = false
  dialogsStore.confirm.checkBoxText = ''
  dialogsStore.confirm.checkBox2Text = ''
  dialogsStore.confirm.checkBox2RequiresPrimary = false
  dialogsStore.confirm.confirmText = t('common.import')
  dialogsStore.confirm.text = t('settings_labels.database.import_library_confirm', {
    name: item.name,
  })
  dialogsStore.confirm.show = true
  dialogsStore.confirm.action = async () => {
    await runImportIntoActive(item)
  }
}

async function runImportIntoActive(item: DatabaseEntry) {
  dialogsStore.process.show = true
  dialogsStore.process.text = t('settings_labels.database.importing_library_progress')

  const abortController = new AbortController()
  let lastError = ''
  let matchedCount = 0
  let createdCount = 0
  let tagsCount = 0
  let linksCount = 0
  let hasCompleteEvent = false

  try {
    await typedApi.streamMergeLibrary(
      {sourceDatabaseId: item.id, copyGeneratedAssets: true},
      {signal: abortController.signal},
      (event) => {
        if (event.type === 'progress') {
          const phase = event.phase ? String(event.phase) : ''
          const processed = Number(event.processed) || 0
          const total = Number(event.total) || 0
          const progress = total > 0 ? ` (${processed}/${total})` : ''
          dialogsStore.process.text = `${t('settings_labels.database.importing_library_progress')} ${phase}${progress}`
        } else if (event.type === 'complete') {
          hasCompleteEvent = true
          matchedCount = Number(event.mediaMatched) || 0
          createdCount = Number(event.mediaCreated) || 0
          tagsCount = Number(event.tagsCreated) || 0
          linksCount = Number(event.linksAdded) || 0
        } else if (event.type === 'error') {
          lastError = event.code === 'library_busy'
            ? t('settings_labels.database.import_library_busy')
            : event.code === 'library_importing' || event.code === 'library_restoring'
              ? t('settings_labels.database.import_library_in_progress')
              : String(event.message || t('settings_labels.database.import_library_failed'))
        }
      },
    )

    if (lastError) {
      setNotification({type: 'error', text: lastError})
      return
    }

    setNotification({
      type: 'success',
      text: t('settings_labels.database.import_library_done', {
        matched: matchedCount,
        created: createdCount,
        tags: tagsCount,
        links: linksCount,
      }),
    })
  } catch (error) {
    console.error('Failed to import library:', error)
    if (hasCompleteEvent && !lastError) {
      setNotification({
        type: 'success',
        text: t('settings_labels.database.import_library_done', {
          matched: matchedCount,
          created: createdCount,
          tags: tagsCount,
          links: linksCount,
        }),
      })
      return
    }
    const message = error instanceof Error ? error.message : ''
    setNotification({
      type: 'error',
      text: /failed to fetch|networkerror|load failed/i.test(message)
        ? t('settings_labels.database.import_library_connection_lost')
        : (message || t('settings_labels.database.import_library_failed')),
    })
  } finally {
    dialogsStore.process.show = false
    dialogsStore.process.text = null
  }
}

function changeIcon(selectedIcon: string) {
  dbIcon.value = selectedIcon
}

async function addDb() {
  await formRef.value?.validate()
  if (!valid.value) return

  const databasesList = getConfigDatabases()

  const icon = dbIcon.value === DEFAULT_DB_ICON ? undefined : dbIcon.value

  databasesList.push({
    id: Date.now().toString(16),
    name: dbName.value,
    active: false,
    createdAt: Date.now(),
    ...(icon ? {icon} : {}),
  })

  setConfigDatabases(databasesList)
  await updateConfig({databases: databasesList})
  databases.value = databasesList

  db.value = [...databases.value].sort(
    (a, b) => b.createdAt - a.createdAt,
  )[0] ?? null

  pendingStarterMetaDbId.value = createStarterMeta.value && db.value
    ? db.value.id
    : null

  dialogDb.value = false
  dialogActivateConfirm.value = true
}

async function updateDb() {
  await formRef.value?.validate()
  if (!valid.value || !db.value) return

  const databasesList = getConfigDatabases()
  const target = databasesList.find(i => i.id === db.value?.id)
  if (!target) return

  target.name = dbName.value
  const icon = dbIcon.value === DEFAULT_DB_ICON ? undefined : dbIcon.value
  if (icon) {
    target.icon = icon
  } else {
    delete target.icon
  }

  setConfigDatabases(databasesList)
  await updateConfig({databases: databasesList})
  databases.value = databasesList

  dialogDb.value = false
}

async function duplicateDb() {
  await formRef.value?.validate()
  if (!valid.value || !db.value) return

  const source = db.value
  dialogDb.value = false
  dialogsStore.process.show = true
  dialogsStore.process.text = t('settings_labels.database.duplicating_database_progress')

  try {
    const icon = dbIcon.value === DEFAULT_DB_ICON ? undefined : dbIcon.value
    const {data} = await typedApi.duplicateDb({
      id: source.id,
      name: dbName.value,
      ...(icon ? {icon} : {}),
      includeGeneratedCache: includeGeneratedCache.value,
    })

    const databasesList = [
      ...getConfigDatabases(),
      data.database,
    ]
    setConfigDatabases(databasesList)
    await updateConfig({databases: databasesList})
    databases.value = databasesList
    await loadDatabaseSizes()

    db.value = data.database
    dialogActivateConfirm.value = true
    setNotification({
      type: 'success',
      text: t('settings_labels.database.database_duplicated'),
    })
  } catch (error) {
    console.error('Failed to duplicate database:', error)
    setNotification({
      type: 'error',
      text: error instanceof Error ? error.message : t('common.error'),
    })
  } finally {
    dialogsStore.process.show = false
    dialogsStore.process.text = null
  }
}

function syncActiveDatabase(databaseId: string) {
  const databasesList = getConfigDatabases().map((entry) => ({
    ...entry,
    active: entry.id === databaseId,
  }))

  setConfigDatabases(databasesList)
  databases.value = databasesList
}

async function applyPendingStarterMeta(databaseId: string) {
  if (pendingStarterMetaDbId.value !== databaseId) return
  pendingStarterMetaDbId.value = null

  try {
    const {data: mediaTypes} = await typedApi.getMediaTypes()
    const mediaTypeIds = (mediaTypes || [])
      .filter((mediaType) => mediaType.type === 'video' || mediaType.type === 'image')
      .map((mediaType) => Number(mediaType.id))
      .filter((id) => id > 0)

    if (!mediaTypeIds.length) return

    await ensureStarterMeta({mediaTypeIds})
  } catch (error) {
    console.error('Failed to create starter meta for new database:', error)
    setNotification({
      type: 'error',
      text: error instanceof Error ? error.message : t('common.error'),
    })
  }
}

async function activateDb() {
  if (!db.value) return

  const targetId = db.value.id
  dialogActivateConfirm.value = false
  dialogsStore.process.show = true

  try {
    await typedApi.switchDatabase({databaseId: targetId})
    syncActiveDatabase(targetId)
    await reloadApplicationAfterDatabaseChange()
    await loadDatabaseSizes()
    await applyPendingStarterMeta(targetId)
    setNotification({
      type: 'success',
      text: t('settings_labels.database.database_activated'),
    })
  } catch (error) {
    console.error('Failed to activate database:', error)
    setNotification({
      type: 'error',
      text: error instanceof Error ? error.message : t('common.error'),
    })
  } finally {
    dialogsStore.process.show = false
  }
}

async function confirmRemoving(item: DatabaseEntry) {
  db.value = item

  dialogsStore.confirm.variant = 'delete'
  dialogsStore.confirm.checkBox = false
  dialogsStore.confirm.checkBox2 = false
  dialogsStore.confirm.checkBoxText = ''
  dialogsStore.confirm.checkBox2Text = ''
  dialogsStore.confirm.checkBox2RequiresPrimary = false
  dialogsStore.confirm.text = t('settings_labels.database.delete_database_confirm', {name: item.name})
  dialogsStore.confirm.show = true
  dialogsStore.confirm.action = async () => {
    await typedApi.deleteDb({
      id: item.id,
    })

    const databasesList = getConfigDatabases().filter(i => i.id !== item.id)

    setConfigDatabases(databasesList)
    await updateConfig({databases: databasesList})
    databases.value = databasesList
  }
}

onMounted(loadDatabaseSizes)
onBeforeUnmount(() => {
  clearInterval(clock)
  if (backupDoneTimer) clearTimeout(backupDoneTimer)
})
watch(databases, loadDatabaseSizes)
</script>

<style scoped>
.databases__hint {
  line-height: 1.45;
  max-width: 42rem;
}

.databases__toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 12px;
  padding-block: 4px 8px;
}

.databases__list-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px 12px;
}

.databases__summary {
  margin-right: auto;
  min-width: 0;
}

.databases__list {
  display: grid;
  gap: 10px;
}

.databases__sort {
  display: flex;
  justify-content: flex-end;
  flex: 0 1 220px;
  min-width: 0;
}

.databases__sort :deep(.page-picker-field) {
  max-width: 100%;
}

.databases-card {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 12px;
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

.databases-card--clickable {
  cursor: pointer;
}

.databases-card--clickable:hover {
  border-color: rgba(var(--v-theme-primary), 0.22);
  background: rgba(var(--v-theme-primary), 0.04);
  box-shadow: 0 8px 24px rgba(var(--v-theme-on-surface), 0.06);
  transform: translateY(-1px);
}

.databases-card--active {
  border-color: rgba(var(--v-theme-success), 0.28);
  background:
    linear-gradient(135deg, rgba(var(--v-theme-success), 0.1), rgba(var(--v-theme-success), 0.03));
  box-shadow: 0 0 0 1px rgba(var(--v-theme-success), 0.12);
}

.databases-card__icon {
  flex: 0 0 42px;
  width: 42px;
  height: 42px;
  border-radius: 14px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), 0.1);
}

.databases-card--active .databases-card__icon {
  color: rgb(var(--v-theme-success));
  background: rgba(var(--v-theme-success), 0.14);
}

.databases-card__meta {
  flex: 1 1 auto;
  min-width: 0;
}

.databases-card__title-row {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.databases-card__title {
  font-size: 0.975rem;
  font-weight: 650;
  line-height: 1.3;
  letter-spacing: -0.01em;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.databases-card__badge {
  flex: 0 0 auto;
}

.databases-card__stats {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 12px;
  margin-top: 4px;
}

.databases-card__stat {
  display: inline-flex;
  align-items: center;
  color: rgba(var(--v-theme-on-surface), 0.58);
  font-size: 0.75rem;
  line-height: 1.35;
  font-variant-numeric: tabular-nums;
}

.databases-card__compact {
  text-transform: none;
  letter-spacing: 0;
}

.databases-card__stat--mono {
  font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
  font-size: 0.7rem;
  opacity: 0.9;
}

.databases-card__stat--strong {
  color: rgba(var(--v-theme-on-surface), 0.78);
  font-weight: 600;
}

.databases-card__stat--ok {
  color: rgb(var(--v-theme-success));
  font-weight: 600;
}

.databases-card__stat--warn {
  color: rgb(var(--v-theme-warning));
  font-weight: 600;
}

.databases-card__bar {
  margin-top: 8px;
  height: 5px;
  border-radius: 999px;
  overflow: hidden;
  background: rgba(var(--v-theme-on-surface), 0.08);
}

.databases-card__bar-fill {
  height: 100%;
  border-radius: inherit;
  background: linear-gradient(
    90deg,
    rgba(var(--v-theme-primary), 0.55),
    rgba(var(--v-theme-primary), 0.9)
  );
  transition: width 0.35s ease;
}

.databases-card--active .databases-card__bar-fill {
  background: linear-gradient(
    90deg,
    rgba(var(--v-theme-success), 0.55),
    rgba(var(--v-theme-success), 0.9)
  );
}

.databases-card__actions {
  display: flex;
  flex: 0 0 150px;
  justify-content: flex-end;
  align-items: center;
  gap: 10px;
}

.databases-card__action-group {
  display: flex;
  align-items: center;
  gap: 0;
  padding: 2px;
  border-radius: 999px;
  border: 1px solid rgba(var(--v-theme-on-surface), .08);
  background: rgba(var(--v-theme-surface), .85);
}

.databases-card__action-group :deep(.v-btn) {
  --v-btn-height: 24px;
}

.databases__backup-btn {
  transition: background-color .2s ease;
}

.databases__toolbar :deep(.backup-create-button) {
  transition: transform .15s ease;
}

.databases__toolbar :deep(.backup-create-button:has(.databases__backup-btn:active)) {
  transform: scale(.97);
}

@media (max-width: 700px) {
  .databases__sort {
    flex: 0 0 auto;
  }

  .databases-card {
    display: grid;
    grid-template-columns: 42px minmax(0, 1fr);
    grid-template-areas:
      'icon actions'
      'meta meta';
    column-gap: 16px;
  }

  .databases-card__icon {
    grid-area: icon;
  }

  .databases-card__meta {
    grid-area: meta;
  }

  .databases-card__actions {
    grid-area: actions;
  }
}
</style>
