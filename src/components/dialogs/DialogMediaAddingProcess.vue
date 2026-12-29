<template>
  <AppDialog
    :model-value="task.dialogProcess"
    :title="t('media.adding.title')"
    :subtitle="t('media.adding.process_source', {source: task.remoteImport?.source || t('media.adding.source_local')})"
    icon="progress-upload"
    size="lg"
    persistent
    :buttons="buttons"
    card-class="media-adding-process"
    @close="closeProcessDialog"
  >
    <template #toolbar>
      <v-progress-linear
        :model-value="task.progress"
        :indeterminate="progressIndeterminate"
        :striped="task.active && !task.stopped"
        height="22"
        :color="task.finished ? outcomeColor : 'primary'"
        rounded
      >
        <template #default="{ value }">
          <strong class="process-percents">{{ progressIndeterminate ? t('common.loading') : `${Math.ceil(value)} %` }}</strong>
        </template>
      </v-progress-linear>

      <div class="media-adding-process__state" role="status" aria-live="polite">
        <div class="media-adding-process__status">{{ task.status }}</div>
        <div v-if="task.finished && resultSummary" class="media-adding-process__summary">{{ resultSummary }}</div>
        <div v-else-if="!task.finished" class="text-medium-emphasis text-caption">{{ task.processed }}</div>
      </div>

      <v-tabs
        v-model="activeResult"
        @click="keepPickedResult"
        color="primary"
        show-arrows
        :aria-label="t('media.adding.title')"
        class="media-adding-process__tabs"
      >
        <v-tab value="added" prepend-icon="mdi-plus">
          {{ t('common.added') }}
          <v-badge v-if="addedTotal > 0" inline color="primary" class="ms-2" :content="addedTotal" />
        </v-tab>
        <v-tab value="existing" :prepend-icon="duplicateMarkers.inLibrary.icon">
          {{ t('common.existing') }}
          <v-badge v-if="existingTotal > 0" inline color="primary" class="ms-2" :content="existingTotal" />
        </v-tab>
        <v-tab v-if="task.remoteImport" value="skipped" prepend-icon="mdi-skip-next-outline">
          {{ t('media.adding.skipped') }}
          <v-badge v-if="task.remoteImport.skipped > 0" inline color="primary" class="ms-2" :content="task.remoteImport.skipped" />
        </v-tab>
        <v-tab value="errors" prepend-icon="mdi-alert-circle-outline">
          {{ t('common.errors') }}
          <v-badge v-if="task.errors.length > 0" inline color="primary" class="ms-2" :content="task.errors.length" />
        </v-tab>
      </v-tabs>
    </template>

    <div class="process-dialog-body">
      <v-tabs-window v-model="activeResult">
        <v-tabs-window-item value="added">
          <MediaAddingFileList v-if="task.added.length" :items="task.added">
            <template v-if="addedListCapped" #footer>
              <div class="text-caption text-medium-emphasis pa-3">
                {{ t('media.adding.added_list_capped', {shown: task.added.length, total: addedTotal}) }}
              </div>
            </template>
          </MediaAddingFileList>
          <div v-else class="text-body-2 text-medium-emphasis">{{ t('common.no_results') }}</div>
        </v-tabs-window-item>

        <v-tabs-window-item value="existing">
          <section class="process-dialog-section process-dialog-section--lists">
            <div
              v-if="existingTotal === 0"
              class="text-body-2 text-medium-emphasis"
            >
              {{ t('common.no_results') }}
            </div>
            <!-- Existing files (by path) -->
            <div v-if="duplicates_by_path.length" class="process-list-item">
              <MediaAddingFileList :items="duplicates_by_path">
                <template #default="{ item }">
                  <DuplicatePathRow
                    :icon="duplicateMarkers.inLibrary.icon"
                    :color="duplicateMarkers.inLibrary.color"
                    :label="t('media.adding.duplicate_file_in_library')"
                    :path="item"
                  />
                </template>
              </MediaAddingFileList>
            </div>

            <!-- Moved files (same content, old path missing) -->
            <div v-if="moved_files.length" class="process-list-item">
              <div class="process-list-row">
                <v-chip
                  @click="is_show_moved_files = !is_show_moved_files"
                  :text="t('media.adding.moved_files_count', {count: moved_files.length})"
                  :prepend-icon="duplicateMarkers.moved.icon"
                  color="secondary"
                  size="small"
                />
                <div class="process-list-row__actions">
                  <v-btn
                    @click="relinkMovedFiles"
                    :disabled="task.active"
                    color="primary"
                    variant="flat"
                    rounded
                    size="small"
                  >
                    <v-icon icon="mdi-folder-move" start/>
                    {{ t('media.adding.relink_moved_files') }}
                  </v-btn>
                </div>
              </div>
              <MediaAddingFileList v-if="is_show_moved_files" :items="moved_files" class="mt-2">
                <template #default="{ item }">
                  <DuplicatePathRow
                    :icon="duplicateMarkers.incoming.icon"
                    :color="duplicateMarkers.incoming.color"
                    :label="t('media.adding.duplicate_file_incoming')"
                    :path="item.path"
                  />
                  <DuplicatePathRow
                    :icon="duplicateMarkers.movedOld.icon"
                    :color="duplicateMarkers.movedOld.color"
                    :label="t('media.adding.duplicate_file_old_path')"
                    :path="item.duplicate?.path"
                  />
                </template>
              </MediaAddingFileList>
            </div>

            <!-- Duplicates by content hash -->
            <div v-if="duplicates_by_content_hash.length" class="process-list-item">
              <div class="process-list-row">
                <v-chip
                  @click="is_show_duplicates_by_content_hash = !is_show_duplicates_by_content_hash"
                  :text="t('media.adding.duplicates_by_content_count', {count: duplicates_by_content_hash.length})"
                  :prepend-icon="duplicateMarkers.contentDuplicate.icon"
                  color="warning"
                  size="small"
                />
                <div class="process-list-row__actions">
                  <v-btn
                    @click="deleteDuplicates('incoming')"
                    :disabled="task.active || deletingDuplicates || !incomingDeletions.length"
                    color="error"
                    variant="flat"
                    rounded
                    size="small"
                  >
                    <v-icon :icon="duplicateMarkers.incomingDelete.icon" start/>
                    {{ t('media.adding.delete_incoming_files') }}
                  </v-btn>
                  <v-btn
                    @click="deleteDuplicates('existing')"
                    :disabled="task.active || deletingDuplicates || !existingDeletions.length"
                    color="error"
                    variant="flat"
                    rounded
                    size="small"
                  >
                    <v-icon :icon="duplicateMarkers.inLibraryDelete.icon" start/>
                    {{ t('media.adding.delete_existing_files') }}
                  </v-btn>
                </div>
              </div>
              <div
                v-if="!incomingDeletions.length && !existingDeletions.length"
                class="text-caption text-medium-emphasis mt-1"
              >
                {{ t('media.adding.duplicates_only_in_library') }}
              </div>
              <MediaAddingFileList v-if="is_show_duplicates_by_content_hash" :items="duplicates_by_content_hash" class="mt-2">
                <template #default="{ item }">
                  <DuplicatePathRow
                    v-if="pathsLookSame(item.path, item.duplicate?.path)"
                    :icon="duplicateMarkers.inLibrary.icon"
                    :color="duplicateMarkers.inLibrary.color"
                    :label="t('media.adding.duplicate_file_in_library')"
                    :path="item.path"
                  />
                  <template v-else>
                    <DuplicatePathRow
                      :icon="duplicateMarkers.incoming.icon"
                      :color="duplicateMarkers.incoming.color"
                      :label="t('media.adding.duplicate_file_incoming')"
                      :path="item.path"
                    />
                    <DuplicatePathRow
                      :icon="item.duplicate?.id ? duplicateMarkers.inLibrary.icon : duplicateMarkers.incoming.icon"
                      :color="item.duplicate?.id ? duplicateMarkers.inLibrary.color : duplicateMarkers.incoming.color"
                      :label="item.duplicate?.id ? t('media.adding.duplicate_file_in_library') : t('media.adding.duplicate_file_incoming')"
                      :path="item.duplicate?.path"
                    />
                  </template>
                </template>
              </MediaAddingFileList>
            </div>
          </section>
        </v-tabs-window-item>

        <v-tabs-window-item v-if="task.remoteImport" value="skipped">
          <div class="text-body-2 text-medium-emphasis mb-2">
            {{ task.remoteImport.skipped ? t('media.adding.skipped_count', {count: task.remoteImport.skipped}) : t('common.no_results') }}
          </div>
          <MediaAddingFileList v-if="task.remoteImport.skippedPaths.length" :items="task.remoteImport.skippedPaths" />
        </v-tabs-window-item>

        <v-tabs-window-item value="errors">
          <MediaAddingFileList v-if="task.errors.length" :items="task.errors" />
          <div v-else class="text-body-2 text-medium-emphasis">{{ t('common.no_results') }}</div>
        </v-tabs-window-item>
      </v-tabs-window>

      <section
        v-if="task.finished && task.remoteImport?.retry && task.remoteImport.remaining"
        class="process-dialog-section"
      >
        <v-btn color="primary" variant="tonal" rounded="lg" @click="task.remoteImport.retry()">
          {{ t('media.adding.retry_remaining', {count: task.remoteImport.remaining}) }}
        </v-btn>
        <div class="text-caption text-medium-emphasis mt-2">{{ t('media.adding.retry_remaining_hint') }}</div>
      </section>

      <section
        v-if="activeResult === 'added' && canEnhance"
        class="process-dialog-section"
      >
        <MediaAddingEnhance
          v-model:selection="smartWizard"
          :steps="enhanceSteps"
          :downloads="enhanceDownloads(missingModels)"
          :people-category="hasFacePeopleCategory"
          :running="smartWizardRunning"
          :blocked="smartWizardBlocked"
          :progress="smartWizardProgress"
          :status="smartWizardStatus"
          :summary="smartWizardSummaryLines"
          @run="runSmartLibraryWizard"
          @stop="stopBackgroundJobs"
        >
          <div v-if="smartWizardSummary?.clipIndexed" class="mt-2">
            <div class="text-caption text-medium-emphasis mb-1">
              {{ t('media.adding.make_library_smart_find_scene_tip') }}
            </div>
            <v-btn color="primary" rounded variant="tonal" size="small" @click="openFindSceneFromEnhance">
              <v-icon icon="mdi-movie-search-outline" start size="18"/>
              {{ t('media.adding.make_library_smart_find_scene_cta') }}
            </v-btn>
          </div>
        </MediaAddingEnhance>
      </section>

      <!-- Suggested tags -->
      <section
        v-if="activeResult === 'added' && task.added.length > 0 && task.finished && pendingReviewTagCount"
        class="process-dialog-section process-dialog-section--review"
      >
        <div class="text-body-2 font-weight-medium mb-1">
          {{ t('media.adding.suggested_tags_actions') }}
        </div>
        <div class="text-caption text-medium-emphasis mb-2">
          {{ t('media.adding.make_library_smart_review_cta') }}
        </div>
        <div class="d-flex flex-wrap ga-2">
          <v-btn
            v-if="pendingReviewTagCount"
            @click="acceptAllSuggestedTags"
            :loading="acceptingSuggestedTags"
            :disabled="acceptingSuggestedTags"
            color="primary"
            rounded
            size="small"
            variant="flat"
          >
            <v-icon icon="mdi-tag-check-outline" start/>
            {{ t('media.adding.accept_all_suggested_tags_count', {
              count: pendingReviewTagCount,
            }) }}
          </v-btn>

          <v-btn
            v-if="pathReviewTagNames.length"
            @click="openSuggestedTags"
            color="primary"
            rounded
            size="small"
            variant="outlined"
          >
            <v-icon icon="mdi-tag-plus-outline" start/>
            {{ t('media.adding.review_suggested_tags_count', {
              count: pathReviewTagNames.length,
            }) }}
          </v-btn>
        </div>
      </section>
    </div>
  </AppDialog>
</template>

<script setup lang="ts">
import {ref, computed, nextTick, onMounted, onUnmounted, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import AppDialog from '@/components/elements/AppDialog.vue'
import type {DialogHeaderButton} from '@/components/elements/dialogHeaderTypes'
import MediaAddingFileList from '@/components/dialogs/MediaAddingFileList.vue'
import {mediaAddingOutcome} from '@/services/mediaAddingRun'
import {
  addedVideoEntries, availableEnhanceSteps, defaultEnhanceSelection, enhanceDownloads, selectedEnhanceSteps, type EnhanceStep,
} from '@/utils/mediaAddingEnhance'
import {mediaAddingResultSummary, mediaAddingResultTab, type MediaAddingResultTab} from '@/utils/mediaAddingResult'
import MediaAddingEnhance from '@/components/dialogs/MediaAddingEnhance.vue'
import DuplicatePathRow from "@/components/dialogs/DuplicatePathRow.vue"
import {typedApi} from '@/services/typedApi'
import {suggestTagsForMany} from '@/services/suggestTagsBatch'
import {useAppStore} from '@/stores/app'
import {useTasksStore} from '@/stores/tasks'
import {useItemsStore} from '@/stores/items'
import {useDialogsStore} from '@/stores/dialogs'
import {useEventBus} from '@/utils/eventBus'
import {useItemsListSync} from '@/composable/itemsListSync'
import {useAppShell} from '@/composable/appShell'
import {useMediaAdding} from '@/composable/AddingMedia'
import {useMediaAddingModelStatus} from '@/composable/useMediaAddingModelStatus'
import {useDuplicateFileDeletion} from '@/composable/useDuplicateFileDeletion'
import {
  isContentDuplicate,
  planDuplicateDeletions,
  removeDeletedDuplicates,
  type DuplicateSide,
} from '@/utils/duplicateDeletionPlan'
import type {DuplicateFileDeletion} from '@shared/duplicateFileDeletion'
import {setNotification} from '@/services/notificationService'
import {useHeavyTaskLock} from '@/composable/useHeavyTaskLock'
import {
  ensureModelsDownloaded,
  MODEL_DOWNLOAD_SIZES_MB,
  type PendingModelDownload,
} from '@/services/modelDownloadConsent'
import {applyFaceDetectStatusEvent} from '@/utils/faceDetectStreamUi'
import {getErrorResponseData} from '@/types/vue'
import {getDefaultParserTagsMetaId} from '@/services/ensureStarterMeta'
import {
  acceptSuggestedTagsAndAssign,
  applyImportPathAutoTags,
  applyNeighborSuggestionsToMedia,
} from '@/services/importPathAutoTag'
import {
  buildOrganizeMoveItems,
  hasOrganizeByTagPrefs,
  loadOrganizeByTagPrefs,
} from '@/services/organizeMediaByTag'
import {
  flattenNeighborSuggestions,
  neighborSuggestionLabels,
  splitNeighborSuggestionsByCount,
  type NeighborTagSuggestion,
} from '@/services/smartLibrarySuggestions'
import {checkFileExists} from '@/services/fileService'
import {useSettingsStore} from '@/stores/settings'
import {useOperationsStore} from '@/stores/operations'
import {parseMatchAutoBlindTagsForm} from '@/utils/faceSettingsForm'
import {buildVideoGridTaskParams} from '@shared/videoPreview'
import {MEDIA_BULK_LITE_ADDED_CAP} from '@shared/mediaBulkImport'
import {useAutoSceneScrapeBatch} from '@mediachips/plugin-adult/composables/useAutoSceneScrapeBatch'

interface MediaDuplicateDetails {
  id?: number
  path?: string
  parameter?: string
  reason?: string
}

interface MediaAddingDuplicateEntry {
  path: string
  duplicate?: MediaDuplicateDetails
}

interface NotificationAction {
  id: string
  text: string
  icon: string
  action: () => void | Promise<void>
  hide?: boolean
}

const getDuplicateDetails = (duplicate: unknown): MediaDuplicateDetails | undefined =>
  duplicate as MediaDuplicateDetails | undefined

const getErrorMessage = (error: unknown) =>
  getErrorResponseData<{ message?: string }>(error)?.message
  || (error instanceof Error ? error.message : String(error))

// Shown while tasksStore.mediaAdding.dialogProcess is set. Stays mounted afterwards (see Dialogs.vue),
// so enhancement goes on while the dialog is closed.

// Stores and composables
const {t} = useI18n()
const appStore = useAppStore()
const settingsStore = useSettingsStore()
const tasksStore = useTasksStore()
const {blocked: smartWizardBlocked} = useHeavyTaskLock('smartLibraryWizard')
const itemsStore = useItemsStore()
const operationsStore = useOperationsStore()
const {runBatch: runSceneScrapeBatch} = useAutoSceneScrapeBatch()
const sceneScrapeAvailable = computed(() => typeof runSceneScrapeBatch === 'function')
const dialogsStore = useDialogsStore()
const eventBus = useEventBus()
const listSync = useItemsListSync()
const appShell = useAppShell()
const {parseTagsForAddedMedia} = useMediaAdding()
const {deletingDuplicates, deleteDuplicates: deletePlannedDuplicates} = useDuplicateFileDeletion()

// Reactive state
const buttons = ref<DialogHeaderButton[]>([])
const activeResult = ref<MediaAddingResultTab>('added')
let resultPicked = false
/** Grows with every new adding run; background jobs compare it to leave the results of a newer run alone. */
let runId = 0
const is_show_duplicates_by_content_hash = ref(true)
const is_show_moved_files = ref(true)
const {missingModels, refreshModels} = useMediaAddingModelStatus()
const acceptingSuggestedTags = ref(false)
const neighborReviewSuggestions = ref<NeighborTagSuggestion[]>([])
const smartWizardSummary = ref<{
  pathCreated?: number
  pathApplied?: number
  pathMedia?: number
  grids?: number
  faces?: number
  blindTags?: number
  clipIndexed?: boolean
  tagsAutoApplied?: number
  tagsPendingReview?: number
  organize?: 'done' | 'needs_setup' | 'skipped'
} | null>(null)
const defaultSelection = () => defaultEnhanceSelection(
  parseMatchAutoBlindTagsForm(settingsStore['faceMatch.autoBlindTags'], false),
)
const smartWizard = ref(defaultSelection())
const smartWizardRunning = ref(false)
const smartWizardProgress = ref(0)
const smartWizardStatus = ref('')
let smartWizardAbort: AbortController | null = null

const hasFacePeopleCategory = computed(() => {
  const metaId = Number(settingsStore['faceMatch.performerMetaId'] || 0)
  return Number.isFinite(metaId) && metaId > 0
})

/** Hides the dialog. Adding and enhancement go on and can be stopped from the task list. */
const closeProcessDialog = () => {
  tasksStore.mediaAdding.dialogProcess = false
}

/** Media ids of another library must not be used once it is switched. */
const stopBackgroundJobs = () => {
  smartWizardAbort?.abort()
}

const resetRunResults = () => {
  smartWizard.value = defaultSelection()
  smartWizardSummary.value = null
  neighborReviewSuggestions.value = []
  smartWizardProgress.value = 0
  smartWizardStatus.value = ''
}

const duplicateMarkers = {
  inLibrary: {
    icon: 'mdi-database-check',
    color: 'info',
  },
  incoming: {
    icon: 'mdi-file-import-outline',
    color: 'warning',
  },
  incomingDelete: {
    icon: 'mdi-file-remove-outline',
    color: 'error',
  },
  inLibraryDelete: {
    icon: 'mdi-database-remove-outline',
    color: 'error',
  },
  contentDuplicate: {
    icon: 'mdi-file-compare',
    color: 'warning',
  },
  moved: {
    icon: 'mdi-folder-move-outline',
    color: 'secondary',
  },
  movedOld: {
    icon: 'mdi-database-off-outline',
    color: 'secondary',
  },
}

// Computed properties
const task = computed(() => tasksStore.mediaAdding)
// While folders are being listed the number of files is unknown, and "0 %" looks like a frozen window.
const progressIndeterminate = computed(() => task.value.active && (task.value.remoteImport
  ? ['scanning', 'resolving'].includes(task.value.remoteImport.phase || '')
  : !task.value.total && !task.value.stopped))
const addedTotal = computed(() => {
  const total = Number(task.value.addedTotal || 0)
  return total > 0 ? total : task.value.added.length
})
const existingTotal = computed(() =>
  Math.max(duplicates_by_path.value.length, task.value.remoteImport?.inLibrary || 0)
  + moved_files.value.length + duplicates_by_content_hash.value.length,
)
const resultCounts = computed(() => ({
  added: addedTotal.value,
  existing: existingTotal.value,
  skipped: task.value.remoteImport?.skipped || 0,
  errors: task.value.errors.length,
}))
const resultSummary = computed(() => mediaAddingResultSummary(resultCounts.value)
  .map(({tab, count}) => `${t(tab === 'skipped' ? 'media.adding.skipped' : `common.${tab}`)}: ${count}`)
  .join(' · '))
const outcomeColor = computed(() => mediaAddingOutcome(task.value).color)
const keepPickedResult = () => { resultPicked = true }
const showRelevantResult = () => {
  if (!resultPicked) activeResult.value = task.value.finished ? mediaAddingResultTab(resultCounts.value) : 'added'
}
const addedListCapped = computed(() =>
  addedTotal.value > task.value.added.length
  && task.value.added.length >= MEDIA_BULK_LITE_ADDED_CAP,
)
const isAddedVideo = computed(() => addedVideoEntries(task.value.addedMedia, task.value.addedMediaType).length > 0)
const canEnhance = computed(() => task.value.finished && task.value.addedMedia.length > 0)
const enhanceSteps = computed(() => availableEnhanceSteps({
  video: isAddedVideo.value,
  remote: Boolean(task.value.remoteImport),
  sceneScrape: sceneScrapeAvailable.value,
}))

const uniqueNames = (items: string[]) => {
  const seen = new Set<string>()
  return items.filter((name) => {
    const key = String(name || '').trim().toLowerCase()
    if (!key || seen.has(key)) return false
    seen.add(key)
    return true
  })
}

const pathReviewTagNames = computed(() => uniqueNames(task.value.suggestedTags || []))

const pendingReviewTagCount = computed(() =>
  pathReviewTagNames.value.length
  + neighborReviewSuggestions.value.length,
)

const smartWizardSummaryLines = computed(() => {
  const summary = smartWizardSummary.value
  if (!summary) return [] as string[]
  const lines: string[] = []
  if (summary.pathApplied != null || summary.pathCreated != null) {
    // Remote files report only the number of links.
    if (!summary.pathApplied) lines.push(t('media.adding.reparse_tags_none'))
    else if (summary.pathCreated == null) lines.push(t('media.adding.reparse_tags_added', {count: summary.pathApplied}))
    else {
      lines.push(t('media.adding.make_library_smart_path_tags_done', {
        created: summary.pathCreated,
        applied: summary.pathApplied,
        media: summary.pathMedia || 0,
      }))
    }
  }
  if (summary.grids != null) {
    lines.push(t('media.adding.make_library_smart_summary_grids', {
      count: summary.grids,
    }))
  }
  if (summary.faces != null) {
    lines.push(t('media.adding.faces_found', {count: summary.faces}))
  }
  if (summary.blindTags) {
    lines.push(t('media.adding.make_library_smart_blind_faces_done', {
      tags: summary.blindTags,
      faces: summary.faces || 0,
    }))
  }
  if (summary.clipIndexed) {
    lines.push(t('media.adding.make_library_smart_summary_clip_indexed'))
  }
  if (summary.tagsAutoApplied) {
    lines.push(t('media.adding.make_library_smart_summary_auto_applied', {
      count: summary.tagsAutoApplied,
    }))
  }
  if (summary.tagsPendingReview) {
    lines.push(t('media.adding.make_library_smart_summary_pending_review', {
      count: summary.tagsPendingReview,
    }))
  }
  if (summary.organize === 'done') {
    lines.push(t('media.adding.make_library_smart_summary_organize_done'))
  } else if (summary.organize === 'needs_setup') {
    lines.push(t('media.adding.make_library_smart_summary_organize_needs_setup'))
  }
  return lines
})

function addedMediaIds(): number[] {
  return (task.value.addedMedia || [])
    .map((entry) => Number(entry.mediaId))
    .filter((id) => Number.isFinite(id) && id > 0)
}

async function preflightSmartWizardModels(steps: EnhanceStep[], onProgress: (text: string) => void) {
  const pending: PendingModelDownload[] = []
  const add = (
    kind: PendingModelDownload['kind'],
    name: string,
    download: (onProgress?: Parameters<PendingModelDownload['download']>[0]) => Promise<unknown>,
  ) => {
    if (!missingModels.value[kind]) return
    pending.push({
      kind, name, sizeMb: MODEL_DOWNLOAD_SIZES_MB[kind], download: async (report) => { await download(report) },
    })
  }

  if (!steps.includes('faces') && !steps.includes('clip')) return
  await refreshModels()
  if (steps.includes('faces')) {
    add('faceDetect', t('ai.models.face_detect'), (report) => typedApi.downloadFaceModel({}, report))
    add('faceEmbed', t('ai.models.face_embed'), (report) => typedApi.downloadFaceEmbedModel({}, report))
  }
  if (steps.includes('clip')) {
    add('clip', t('ai.models.clip'), (report) => typedApi.downloadClipModel({}, report))
  }
  if (!pending.length) return

  const consent = await ensureModelsDownloaded({models: pending, t, onProgress})
  await refreshModels()
  if (consent === 'cancelled') {
    const error = new Error(t('ai.models.cancelled'))
    ;(error as Error & {code?: string}).code = 'MODEL_DOWNLOAD_CANCELLED'
    throw error
  }
  if (consent === 'error') {
    throw new Error(t('media.adding.make_library_smart_failed'))
  }
}

function openFindSceneFromEnhance() {
  closeProcessDialog()
  appShell.showGlobalSearch()
}

function confirmSmartWizardOrganize(root: string): Promise<boolean> {
  return new Promise((resolve) => {
    let settled = false
    const finish = (value: boolean) => {
      if (settled) return
      settled = true
      resolve(value)
    }
    dialogsStore.confirm.checkBox = false
    dialogsStore.confirm.checkBox2 = false
    dialogsStore.confirm.checkBox2RequiresPrimary = false
    dialogsStore.confirm.checkBoxText = ''
    dialogsStore.confirm.checkBox2Text = ''
    dialogsStore.confirm.variant = 'warning'
    dialogsStore.confirm.confirmText = t('common.move')
    dialogsStore.confirm.text = t('media.adding.make_library_smart_organize_confirm', {root})
    dialogsStore.confirm.action = () => finish(true)
    dialogsStore.confirm.show = true
    const stop = watch(
      () => dialogsStore.confirm.show,
      (show) => {
        if (show) return
        stop()
        finish(false)
      },
    )
  })
}

const duplicates_by_path = computed((): string[] => {
  return (task.value.duplicates as MediaAddingDuplicateEntry[])
    .filter(i => getDuplicateDetails(i.duplicate)?.parameter === 'path')
    .map(i => i.path)
})

const duplicates_by_content_hash = computed((): MediaAddingDuplicateEntry[] =>
  (task.value.duplicates as MediaAddingDuplicateEntry[]).filter(isContentDuplicate))
const incomingDeletions = computed(() => planDuplicateDeletions(task.value.duplicates as MediaAddingDuplicateEntry[], 'incoming'))
const existingDeletions = computed(() => planDuplicateDeletions(task.value.duplicates as MediaAddingDuplicateEntry[], 'existing'))

const moved_files = computed((): MediaAddingDuplicateEntry[] => {
  return (task.value.duplicates as MediaAddingDuplicateEntry[]).filter(i => {
    const duplicate = getDuplicateDetails(i.duplicate)
    const parameter = duplicate?.parameter
    return (
      (parameter === 'content_hash' || parameter === 'oshash' || parameter === 'basename_filesize')
      && duplicate?.reason === 'moved'
    )
  })
})

// Methods
const initButtons = () => {
  buttons.value = [{
    icon: "stop",
    text: t("common.stop"),
    color: "error",
    action: stop,
  }]
}

const clearStopButton = () => {
  buttons.value = []
}

const syncStopButton = () => {
  const running = Boolean(task.value?.active && !task.value?.finished && !task.value?.stopped && !task.value.remoteImport?.stopping)
  if (running) {
    if (!buttons.value.length) initButtons()
    return
  }
  clearStopButton()
}

const stop = () => {
  if (task.value.remoteImport) {
    task.value.remoteImport.stop()
    clearStopButton()
    return
  }
  tasksStore.mediaAdding.stopped = true
  clearStopButton()
  const notificationTaskId = task.value.notificationTaskId
  if (notificationTaskId) {
    tasksStore.updateTask(notificationTaskId, {
      action: undefined,
      done: true,
      subtitle: t('common.stop'),
    })
  }
}

const pathsLookSame = (left: unknown, right: unknown) => {
  if (!left || !right) return false
  return left === right || String(left).toLowerCase() === String(right).toLowerCase()
}

const deleteDuplicates = (side: DuplicateSide) => {
  const plan = side === 'incoming' ? incomingDeletions.value : existingDeletions.value
  if (!plan.length || deletingDuplicates.value) return
  dialogsStore.confirm.variant = 'delete'
  dialogsStore.confirm.text = t(`media.adding.delete_${side}_files_confirm`, {count: plan.length})
  dialogsStore.confirm.confirmText = t(`media.adding.delete_${side}_files`)
  // Not awaited: comparing large files takes long, and the run has its own progress and stop button.
  dialogsStore.confirm.action = () => { void runDuplicateDeletion(plan) }
  dialogsStore.confirm.show = true
}

const runDuplicateDeletion = async (plan: DuplicateFileDeletion[]) => {
  const deleted = await deletePlannedDuplicates(plan)
  if (!deleted.length) return
  task.value.duplicates = removeDeletedDuplicates(task.value.duplicates as MediaAddingDuplicateEntry[], deleted) as typeof task.value.duplicates
  const ids = deleted.flatMap((item) => item.mediaId ?? [])
  if (ids.length) listSync.getItemsFromDb({ids, type: 'media'})
  eventBus.emit('update:watcher')
}

const relinkMovedFiles = () => {
  if (!moved_files.value.length) return
  // Only a full content hash proves identity. Fingerprint and name+size matches (typical for older libraries)
  // need the user's word, otherwise the server refuses them to protect time markers.
  const needsConfirmation = moved_files.value.some(i => getDuplicateDetails(i.duplicate)?.parameter !== 'content_hash')
  if (!needsConfirmation) return applyMovedFileRelinks(false)
  dialogsStore.confirm.confirmText = t('media.adding.relink_moved_files')
  dialogsStore.confirm.text = t('media.adding.relink_moved_files_confirm', {count: moved_files.value.length})
  dialogsStore.confirm.variant = 'confirm'
  dialogsStore.confirm.action = () => applyMovedFileRelinks(true)
  dialogsStore.confirm.show = true
}

const applyMovedFileRelinks = async (confirmedOriginal: boolean) => {
  const relinkedIds: number[] = []
  const relinkedPaths = new Set<string>()
  let failed = 0
  let lastError: unknown = null

  // One file at a time, so a single changed or inaccessible file does not block the rest.
  for (const dupe of moved_files.value) {
    const duplicate = getDuplicateDetails(dupe.duplicate)
    if (!duplicate?.id || !dupe.path) continue
    try {
      await typedApi.updateMediaPath({id: duplicate.id, path: dupe.path, confirmedOriginal})
      relinkedIds.push(duplicate.id)
      relinkedPaths.add(dupe.path)
    } catch (error) {
      console.error('Error relinking moved file:', dupe.path, error)
      failed++
      lastError = error
    }
  }

  if (relinkedIds.length) {
    // Only what still needs relinking stays in the list.
    task.value.duplicates = task.value.duplicates.filter((entry) =>
      getDuplicateDetails(entry.duplicate)?.reason !== 'moved' || !relinkedPaths.has(entry.path))
    listSync.getItemsFromDb({ids: relinkedIds, type: 'media'})
    eventBus.emit('update:watcher')
  }

  const title = t('media.adding.relink_moved_files')
  if (!failed) {
    setNotification({type: 'success', title, text: t('media.adding.paths_relinked', {count: relinkedIds.length})})
  } else if (relinkedIds.length) {
    setNotification({
      type: 'warning',
      title,
      text: t('media.adding.paths_relinked_partial', {count: relinkedIds.length, failed}),
    })
  } else {
    setNotification({type: 'error', title, text: getErrorMessage(lastError)})
  }
}

const openSuggestedTags = () => {
  const names = uniqueNames([
    ...pathReviewTagNames.value,
    ...neighborSuggestionLabels(neighborReviewSuggestions.value),
  ])
  appShell.openTagsAddWithNames({
    names,
    metaId: getDefaultParserTagsMetaId(appStore.meta, settingsStore.defaultTagCategoryId) ?? undefined,
    title: t('media.adding.suggested_tags_from_added_files'),
    mediaIds: addedMediaIds(),
  })
}

const acceptAllSuggestedTags = async () => {
  const pathNames = pathReviewTagNames.value
  const neighbors = [...neighborReviewSuggestions.value]
  if (!pathNames.length && !neighbors.length) return

  acceptingSuggestedTags.value = true
  try {
    const mediaIds = addedMediaIds()
    let created = 0
    let applied = 0

    if (neighbors.length) {
      const neighborResult = await applyNeighborSuggestionsToMedia(neighbors)
      applied += neighborResult.applied
      neighborReviewSuggestions.value = []
    }

    if (pathNames.length) {
      const metaId = getDefaultParserTagsMetaId(appStore.meta, settingsStore.defaultTagCategoryId)
      if (!metaId) {
        openSuggestedTags()
      } else {
        const pathResult = await acceptSuggestedTagsAndAssign(pathNames, mediaIds)
        created += pathResult.createdTags
        applied += pathResult.applied
        task.value.suggestedTags = []
      }
    }

    listSync.getItemsFromDb({
      ids: mediaIds,
      type: 'media',
    })
    setNotification({
      type: 'success',
      title: t('media.adding.accept_all_suggested_tags'),
      text: t('media.adding.accept_all_suggested_tags_done', {
        created,
        applied,
      }),
    })
  } catch (error) {
    console.error('Error accepting suggested tags:', error)
    setNotification({
      type: 'error',
      title: t('media.adding.accept_all_suggested_tags'),
      text: getErrorMessage(error),
    })
  } finally {
    acceptingSuggestedTags.value = false
  }
}

const openProcessAction = (): NotificationAction => ({
  id: 'open-media-adding-process',
  text: t('media.adding.open_process_dialog'),
  icon: 'open-in-new',
  action: async () => {
    if (task.value.dialogProcess) return
    await nextTick()
    task.value.dialogProcess = true
  },
  hide: true,
})

const runSmartLibraryWizard = async () => {
  if (!canEnhance.value || smartWizardRunning.value) return

  const run = runId
  // Read once: the selection and the run may change while this works in the background.
  const steps = selectedEnhanceSteps(smartWizard.value, enhanceSteps.value)
  if (!steps.length) return
  const blindFaceTags = smartWizard.value.blindFaceTags && hasFacePeopleCategory.value
  const remote = Boolean(task.value.remoteImport)
  const mediaEntries = [...task.value.addedMedia]
  const mediaIds = addedMediaIds()
  // Only the tags and folders steps suit every type; the rest reads video files.
  const videoEntries = addedVideoEntries(mediaEntries, task.value.addedMediaType)
  const videoIds = videoEntries.map((entry) => Number(entry.mediaId)).filter((id) => Number.isFinite(id) && id > 0)
  const mediaTypeId = task.value.addedMediaTypeId
  const heavyToken = await tasksStore.acquireHeavyTask('smartLibraryWizard')
  if (!heavyToken) return

  smartWizardRunning.value = true
  smartWizardProgress.value = 0
  smartWizardSummary.value = {}
  neighborReviewSuggestions.value = []
  smartWizardStatus.value = t('media.adding.make_library_smart')
  const controller = new AbortController()
  smartWizardAbort = controller
  const trayTaskId = tasksStore.setTask({
    title: t('media.adding.make_library_smart'),
    subtitle: '',
    icon: 'auto-fix',
    progress: 0,
    click: () => {
      task.value.dialogProcess = true
    },
    action: () => {
      controller.abort()
    },
  })

  /** The dialog and the task list always show the same step. */
  const report = (text: string, progress = smartWizardProgress.value) => {
    smartWizardStatus.value = text
    smartWizardProgress.value = progress
    tasksStore.updateTask(trayTaskId, {subtitle: text, progress})
  }
  let tagsAutoApplied = 0
  let tagsPendingReview = 0

  try {
    try {
      await preflightSmartWizardModels(steps, report)
    } catch (error) {
      const cancelled = error instanceof Error
        && ((error as Error & {code?: string}).code === 'MODEL_DOWNLOAD_CANCELLED'
          || error.message === t('ai.models.cancelled'))
      smartWizardSummary.value = null
      tasksStore.updateTask(trayTaskId, {
        subtitle: cancelled
          ? t('ai.models.cancelled')
          : t('media.adding.make_library_smart_failed'),
        color: cancelled ? 'warning' : 'error',
        done: true,
        action: undefined,
      })
      if (!cancelled) {
        setNotification({
          type: 'error',
          title: t('media.adding.make_library_smart_failed'),
          text: getErrorMessage(error),
        })
      }
      return
    }

    for (let stepIndex = 0; stepIndex < steps.length; stepIndex++) {
      if (controller.signal.aborted) break
      const step = steps[stepIndex]
      const base = (stepIndex / steps.length) * 100
      const span = 100 / steps.length

      if (step === 'pathTags') {
        report(t('media.adding.make_library_smart_path_tags'), base)
        if (remote) {
          // The library keeps encoded addresses of remote files; readable names are only in this run.
          const applied = await parseTagsForAddedMedia(mediaEntries, {
            onlyNew: true, shouldStop: () => controller.signal.aborted,
          })
          smartWizardSummary.value = {...smartWizardSummary.value, pathApplied: applied}
        } else {
          const result = await applyImportPathAutoTags(mediaIds, {signal: controller.signal})
          smartWizardSummary.value = {
            ...smartWizardSummary.value,
            pathCreated: result.createdTags,
            pathApplied: result.applied,
            pathMedia: result.mediaWithTags,
          }
        }
        if (mediaIds.length) {
          listSync.getItemsFromDb({ids: mediaIds, type: 'media'})
        }
        smartWizardProgress.value = base + span
      }

      if (step === 'grids') {
        let gridsCreated = 0
        for (let i = 0; i < videoEntries.length; i++) {
          if (controller.signal.aborted) break
          const entry = videoEntries[i]
          report(t('media.adding.make_library_smart_grids_progress', {
            processed: i + 1,
            total: videoEntries.length,
          }), base + ((i + 1) / Math.max(videoEntries.length, 1)) * span)
          try {
            await typedApi.taskCreateGrid(buildVideoGridTaskParams(entry.path, `${entry.mediaId}.jpg`))
            gridsCreated += 1
            itemsStore.refreshThumb(entry.mediaId, {broadcast: false})
            eventBus.emit('updateVideoFrames', entry.mediaId)
            listSync.getItemsFromDb({ids: [entry.mediaId], type: 'media'})
          } catch (error) {
            console.error(`Failed to create grid for media ${entry.mediaId}:`, error)
          }
        }
        smartWizardSummary.value = {
          ...smartWizardSummary.value,
          grids: gridsCreated,
        }
      }

      if (step === 'faces') {
        let foundFaces = 0
        report(t('media.adding.make_library_smart_faces'), base)
        await typedApi.streamFaceDetection(
          {
            mediaIds: videoIds,
            paths: videoEntries.map((entry) => entry.path),
            force: false,
            autoBlindTags: blindFaceTags,
          },
          {signal: controller.signal},
          (event: Record<string, unknown>) => {
            if (applyFaceDetectStatusEvent(event, {
              notify: ({type, textKey}) => setNotification({type, text: t(textKey)}),
              updateTask: ({subtitleKey}) => report(t(subtitleKey), base),
            })) return
            if (event.type === 'progress') {
              const processed = Number(event.processed || 0)
              const total = Number(event.total || videoIds.length || 1)
              foundFaces = Number(event.faces || 0)
              report(t('media.adding.face_detection_progress', {
                processed,
                total,
                remaining: Number(event.remaining ?? Math.max(total - processed, 0)),
              }), base + (processed / Math.max(total, 1)) * span)
            }
            if (event.type === 'complete') {
              const blindTags = Number(event.blindTags || 0)
              const faces = Number(event.faces || foundFaces)
              smartWizardSummary.value = {
                ...smartWizardSummary.value,
                faces,
                blindTags: blindTags || undefined,
              }
            }
            if (event.type === 'error') {
              throw new Error(String(event.message || 'Face detection failed'))
            }
          },
        )
        if (videoIds.length) {
          listSync.getItemsFromDb({ids: videoIds, type: 'media'})
        }
      }

      if (step === 'clip') {
        report(t('media.adding.make_library_smart_clip'), base)
        await typedApi.streamBackfill(
          'clipEmbedding',
          {mediaIds: videoIds, signal: controller.signal},
          (event) => {
            if (event.type === 'progress') {
              const processed = Number(event.processed || 0)
              const total = Number(event.total || videoIds.length || 1)
              report(
                t('media.adding.make_library_smart_clip_progress', {processed, total}),
                base + (processed / Math.max(total, 1)) * span,
              )
            }
            if (event.type === 'error') {
              throw new Error(String(event.message || 'CLIP embedding failed'))
            }
          },
        )

        smartWizardSummary.value = {
          ...smartWizardSummary.value,
          clipIndexed: true,
        }
        smartWizardProgress.value = base + span
      }

      if (step === 'chapters') {
        report(t('media.adding.make_library_smart_chapters'), base)
        await typedApi.streamAutoChapterGeneration(
          {
            mediaIds: videoIds,
            force: true,
            useSilence: true,
            locale: String(settingsStore.locale || 'en'),
          },
          {signal: controller.signal},
          (event) => {
            if (event.type === 'progress' || event.type === 'item') {
              const processed = Number(event.processed || 0)
              const total = Math.max(1, Number(event.total || videoIds.length || 1))
              const itemProgress = Math.min(1, Math.max(0, Number(event.itemProgress) || 0))
              const effective = processed + (event.type === 'progress' ? itemProgress : 0)
              const percent = Math.min((effective / total) * 100, 100)
              report(t('media.adding.make_library_smart_chapters_progress', {
                processed,
                total,
                percent: Math.round(percent),
              }), base + (effective / total) * span)
            }
            if (event.type === 'error') {
              throw new Error(String(event.message || 'Auto chapters failed'))
            }
          },
        )
        smartWizardProgress.value = base + span
      }

      if (step === 'neighborTags') {
        report(t('media.adding.make_library_smart_neighbor_tags'), base)
        const response = await suggestTagsForMany(videoIds, {
          apply: false,
          tagLimit: 12,
          neighborLimit: 24,
          minCount: 1,
        })
        if (controller.signal.aborted) break
        const flat = flattenNeighborSuggestions(response.items)
        const {high, low} = splitNeighborSuggestionsByCount(flat)
        if (high.length) {
          const applied = await applyNeighborSuggestionsToMedia(high)
          tagsAutoApplied += applied.applied
        }
        neighborReviewSuggestions.value = low
        tagsPendingReview += low.length
        smartWizardProgress.value = base + span
      }

      if (step === 'scrape') {
        report(t('media.adding.make_library_smart_scrape'), base)
        if (mediaIds.length) {
          listSync.getItemsFromDb({ids: mediaIds, type: 'media'})
        }
        const byId = new Map(
          (itemsStore.entities || []).map((item) => [Number(item.id), item]),
        )
        const videoItems = videoIds.map((id) => {
          const existing = byId.get(id)
          if (existing) return existing
          const entry = mediaEntries.find((row) => Number(row.mediaId) === id)
          return {
            id,
            path: entry?.path,
            mediaTypeId: entry?.mediaTypeId ?? mediaTypeId,
          }
        })
        if (videoItems.length) {
          await runSceneScrapeBatch(videoItems as never[], {clearSelection: false})
        }
        smartWizardProgress.value = base + span
      }

      if (step === 'organize') {
        // Moving files takes its own slot, which would conflict with ours.
        tasksStore.releaseHeavyTask(heavyToken)
        report(t('media.adding.make_library_smart_organize'), base)
        if (mediaIds.length) {
          listSync.getItemsFromDb({ids: mediaIds, type: 'media'})
          operationsStore.create_folder_move_media.ids = [...mediaIds]
          const prefs = loadOrganizeByTagPrefs()
          if (hasOrganizeByTagPrefs(prefs) && prefs) {
            const rootExists = await checkFileExists(prefs.root)
            if (!rootExists) {
              smartWizardSummary.value = {
                ...smartWizardSummary.value,
                organize: 'needs_setup',
              }
              operationsStore.create_folder_move_media.dialog = true
            } else {
              const runOrganize = await confirmSmartWizardOrganize(prefs.root)
              if (runOrganize && !controller.signal.aborted) {
                const mediaById = new Map(
                  (itemsStore.entities || []).map((item) => [Number(item.id), item]),
                )
                for (const entry of mediaEntries) {
                  const id = Number(entry.mediaId)
                  if (!mediaById.has(id)) {
                    mediaById.set(id, {id, path: entry.path, tags: []})
                  }
                }
                const tagsById = new Map(
                  (appStore.tags || []).map((tag) => [Number(tag.id), tag]),
                )
                const moveItems = buildOrganizeMoveItems({
                  ids: mediaIds,
                  root: prefs.root,
                  metaIds: prefs.metaIds,
                  mediaById,
                  tagsById,
                })
                if (moveItems.length) {
                  operationsStore.moving.items = moveItems
                  operationsStore.moving.ids = []
                  operationsStore.moving.callback = (movedIds) => {
                    listSync.getItemsFromDb({ids: movedIds, type: 'media'})
                  }
                  // A stopped or failed move has a notification of its own.
                  const moved = await operationsStore.moveFiles()
                  smartWizardSummary.value = {
                    ...smartWizardSummary.value,
                    organize: moved?.success ? 'done' : 'skipped',
                  }
                } else {
                  smartWizardSummary.value = {
                    ...smartWizardSummary.value,
                    organize: 'needs_setup',
                  }
                  operationsStore.create_folder_move_media.dialog = true
                }
              } else {
                smartWizardSummary.value = {
                  ...smartWizardSummary.value,
                  organize: 'skipped',
                }
              }
            }
          } else {
            smartWizardSummary.value = {
              ...smartWizardSummary.value,
              organize: 'needs_setup',
            }
            operationsStore.create_folder_move_media.dialog = true
          }
        }
        smartWizardProgress.value = base + span
      }
    }

    if (!controller.signal.aborted) {
      smartWizardSummary.value = {
        ...smartWizardSummary.value,
        tagsAutoApplied: tagsAutoApplied || undefined,
        tagsPendingReview: tagsPendingReview || pendingReviewTagCount.value || undefined,
      }
      smartWizardProgress.value = 100
      const summaryText = smartWizardSummaryLines.value.join(' · ')
        || t('media.adding.make_library_smart_done')
      tasksStore.updateTask(trayTaskId, {
        subtitle: summaryText,
        progress: 100,
        color: 'success',
        done: true,
        action: undefined,
      })
      setNotification({
        type: 'success',
        title: t('media.adding.make_library_smart'),
        text: summaryText,
        actions: [openProcessAction()],
      })
    } else {
      tasksStore.removeTask(trayTaskId)
    }
  } catch (error) {
    const isAbortError = error instanceof Error && error.name === 'AbortError'
    if (isAbortError) {
      tasksStore.removeTask(trayTaskId)
    } else {
      console.error('Smart library wizard failed:', error)
      tasksStore.updateTask(trayTaskId, {
        subtitle: t('media.adding.make_library_smart_failed'),
        color: 'error',
        done: true,
        action: undefined,
      })
      setNotification({
        type: 'error',
        title: t('media.adding.make_library_smart_failed'),
        text: getErrorMessage(error),
      })
    }
  } finally {
    tasksStore.releaseHeavyTask(heavyToken)
    if (smartWizardAbort === controller) smartWizardAbort = null
    smartWizardRunning.value = false
    if (run !== runId) resetRunResults()
  }
}


// Lifecycle
const onSuggestedTagsReviewed = (payload: {
  names?: string[]
  mediaIds?: number[]
  assigned?: boolean
}) => {
  const reviewed = new Set(
    (payload.names || []).map((name) => String(name || '').trim().toLowerCase()).filter(Boolean),
  )
  if (!reviewed.size) return

  const remaining = (task.value.suggestedTags || []).filter(
    (name) => !reviewed.has(String(name || '').trim().toLowerCase()),
  )
  task.value.suggestedTags = remaining
}

onMounted(() => {
  syncStopButton()
  eventBus.on('tagsAdd:completed', onSuggestedTagsReviewed)
})

onUnmounted(() => {
  eventBus.off('tagsAdd:completed', onSuggestedTagsReviewed)
  stopBackgroundJobs()
})

// Watchers
watch(() => Boolean(task.value.remoteImport), (remote) => {
  if (!remote && activeResult.value === 'skipped') activeResult.value = 'added'
})

watch(() => tasksStore.mediaAdding.dialogProcess, (open, wasOpen) => {
  if (open) {
    if (!task.value.finished) task.value.active = true
    resultPicked = false
    showRelevantResult()
  }
  // When adding is idle, dismiss the related notification/task with the dialog.
  if (wasOpen && !open && !task.value.active) {
    const notificationTaskId = task.value.notificationTaskId
    if (notificationTaskId) {
      tasksStore.removeTask(notificationTaskId)
      task.value.notificationTaskId = null
    }
  }
}, {immediate: true})

// Sync: a job that ends in the same tick must already see that its run is over.
watch(() => task.value.finished, (finished, wasFinished) => {
  if (finished || !wasFinished) return
  runId++
  resultPicked = false
  activeResult.value = 'added'
  if (!smartWizardRunning.value) resetRunResults()
}, {flush: 'sync'})

watch([() => appStore.dbPath, () => appStore.localhost], stopBackgroundJobs, {flush: 'sync'})

watch(
  () => [task.value?.active, task.value?.finished, task.value?.stopped, task.value.remoteImport?.stopping] as const,
  () => {
    syncStopButton()
  },
)

watch(() => task.value?.finished, (finished) => {
  if (finished) {
    showRelevantResult()
    clearStopButton()
    if (task.value && !task.value.stopped) {
      task.value.progress = 100
    }
    const notificationTaskId = task.value?.notificationTaskId
    if (notificationTaskId) {
      tasksStore.updateTask(notificationTaskId, {
        done: true,
        action: undefined,
      })
    }
  }
})

watch(() => canEnhance.value && enhanceSteps.value.includes('faces'), (needsModels) => {
  if (needsModels) void refreshModels()
}, {immediate: true})
</script>

<style lang="scss" scoped>
.process-percents {
  background-color: rgba(255, 255, 255, 0.5);
  padding: 1px 4px 1px;
  border-radius: 10px;
  line-height: 1;
}

.process-dialog-section {
  margin-bottom: 0;
  padding-bottom: 16px;
  margin-top: 16px;
  border-bottom: 1px solid rgba(var(--v-border-color), var(--v-border-opacity));
}

.process-dialog-section:first-child {
  margin-top: 0;
}

.process-dialog-section:last-child {
  border-bottom: none;
  padding-bottom: 0;
}

.process-dialog-section--review {
  padding: 12px;
  border-radius: 8px;
  background: rgba(var(--v-theme-primary), 0.08);
  border-bottom: none;
}

.process-dialog-section--lists {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.process-list-item {
  min-width: 0;
}

.process-list-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  min-height: 32px;
}

.process-list-row__actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-left: auto;
}

.media-adding-process__state {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  justify-content: space-between;
  gap: 2px 16px;
  margin-top: 10px;
}

/* Long file paths in the status must wrap instead of widening the dialog on phones. */
.media-adding-process__status {
  min-width: 0;
  overflow-wrap: anywhere;
}

.media-adding-process__summary {
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}

.media-adding-process__tabs {
  margin-top: 8px;
}
</style>