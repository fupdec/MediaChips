<template>
  <div>
    <v-dialog
      v-model="appStore.isServerError"
      persistent
      opacity="1"
      width="700"
    >
      <v-alert type="error" variant="flat" class="mb-0" rounded="lg">
        SYSTEM ERROR:
        Failed to start the server.
        The config file may be incorrect.
        <br>
        After updating the config file, please restart the application.
      </v-alert>
    </v-dialog>

    <DialogLogin
      v-if="appStore.isLocked"
      :model-value="appStore.isLocked"
      @close="closeApp"
      @success="appStore.isLocked = false"
    />

    <DialogOnboarding v-if="dialogsStore.onboarding.show"/>
    <DialogAdultOnboarding v-if="adultUiAvailable && dialogsStore.adultOnboarding.show"/>
    <DialogLibraryProfileSuggest v-if="dialogsStore.libraryProfileSuggest.show"/>
    <!-- Always mounted so appShell.showDocumentation() works before the dialog is opened once. -->
    <DialogDocumentation/>
    <DialogLibraryActions v-if="dialogsStore.libraryActions"/>
    <DialogFeedback v-if="dialogsStore.feedback"/>
    <DialogVersionHistory v-if="dialogsStore.versions"/>
    <DialogChangelog v-if="dialogsStore.changelog.show"/>

    <DialogKeyboardShortcuts
      v-if="showKeyboardShortcuts"
      v-model="showKeyboardShortcuts"
      @open-player-docs="openPlayerHotkeyDocs"
    />

    <!-- Keep the host mounted while a remote import runs: closing the picker must not
         unmount Cloud/Drive/NAS sources (that stops the in-flight import via onBeforeUnmount). -->
    <DialogMediaAdding
      v-if="addMediaDialogOpen || keepMediaAddingHost"
      v-model="addMediaDialogOpen"
      hide-activator
      :initial-source="addMediaSource"
      :initial-paths="addMediaInitialPaths"
      :initial-browse-path="addMediaInitialBrowsePath"
    />

    <DialogError v-if="dialogsStore.error.show"/>

    <DialogPaywall v-if="dialogsStore.paywall.show"/>

    <DialogProcess
      v-if="dialogsStore.process.show"
      :dialog="dialogsStore.process.show"
      :text="dialogsStore.process.text ?? undefined"
    />

    <!-- Stays mounted once opened: enhancement and face detection go on while it is closed. -->
    <DialogMediaAddingProcess v-if="mediaAddingProcessEverOpened" />

    <TagsAdd v-if="!itemsStore.type && tagsAddEverNeeded" :button="false" />

    <DialogMediaEditing
      v-if="dialogsStore.mediaEditing.show"
      @close="dialogsStore.mediaEditing.show = false"
    />

    <DialogFaceResults
      v-if="dialogsStore.faceResults.show"
      @close="dialogsStore.closeFaceResults()"
    />

    <DialogEnrollmentQuality
      v-if="dialogsStore.enrollmentQuality.show"
      @close="dialogsStore.closeEnrollmentQuality()"
    />

    <DialogBulkEditingItems
      v-if="dialogsStore.bulkEditingItems"
      @close="dialogsStore.bulkEditingItems = false"
    />

    <DialogTagEditing
      v-if="dialogsStore.tagEditing.show"
      @close="dialogsStore.tagEditing.show = false"
    />

    <DialogTagMerge
      v-if="dialogsStore.tagMerge.show"
    />

    <DialogMediaMerge
      v-if="dialogsStore.mediaMerge.show"
    />

    <DialogMediaCardActions v-if="dialogsStore.mediaCardAction.kind" />
    <DialogDuplicateReview v-if="dialogsStore.duplicateReview.show" />

    <DialogSimilarMediaWall
      v-if="dialogsStore.similarWall.show"
    />

    <DialogMediaTrash
      v-if="dialogsStore.mediaTrash.show"
    />

    <DialogVideoConversion
      v-if="dialogsStore.videoConversion.show"
    />

    <DialogVideoUpscale
      v-if="dialogsStore.videoUpscale.show"
    />

    <DialogTextPreview
      v-if="dialogsStore.textPreview.show"
    />

    <DialogComicReader
      v-if="dialogsStore.comicReader.show"
    />

    <DialogTagCategoryMerge
      v-if="dialogsStore.tagCategoryMerge.show"
    />

    <DialogConfirm
      v-if="dialogsStore.confirm.show"
      :variant="dialogsStore.confirm.variant || 'delete'"
      :dialog="dialogsStore.confirm.show"
      :text="dialogsStore.confirm.text || ''"
      :permanent-text="dialogsStore.confirm.permanentText"
      :warn-original-deletion="dialogsStore.confirm.warnOriginalDeletion"
      :confirm-text="dialogsStore.confirm.confirmText"
      :check-box-text="dialogsStore.confirm.checkBoxText"
      :check-box="dialogsStore.confirm.checkBox"
      :check-box2-text="dialogsStore.confirm.checkBox2Text"
      :check-box2="dialogsStore.confirm.checkBox2"
      :check-box2-requires-primary="dialogsStore.confirm.checkBox2RequiresPrimary"
      :loading="dialogsStore.confirm.busy"
      :auto-close="false"
      @update:check-box="dialogsStore.confirm.checkBox = $event"
      :notice="dialogsStore.confirm.notice"
      :notice-action-text="dialogsStore.confirm.noticeActionText"
      @update:check-box2="dialogsStore.confirm.checkBox2 = $event"
      @close="closeConfirmDialog"
      @confirm="runConfirmDialog"
      @notice-action="runConfirmNoticeAction"
    />

    <DialogDetachCopies
      v-if="dialogsStore.detachCopies.show"
      v-model="dialogsStore.detachCopies.show"
      :initial-prefix="dialogsStore.detachCopies.prefix"
      :media-ids="dialogsStore.detachCopies.mediaIds"
      :all-except-primary="dialogsStore.detachCopies.allExceptPrimary"
      @applied="onDetachCopiesApplied"
    />

    <DialogTagTrashConflict v-if="dialogsStore.tagTrashConflict.show" />

    <DialogPlaylistAdd
      v-if="dialogsStore.playlistAdd.show"
      :dialog="dialogsStore.playlistAdd.show"
      :mediaIds="dialogsStore.playlistAdd.mediaIds"
      @close="dialogsStore.closePlaylistAdd()"
      @add="onPlaylistAdded"
    />

    <DialogAddToTagPhotos
      v-if="dialogsStore.tagPhotoAdd.show"
      :media-ids="dialogsStore.tagPhotoAdd.mediaIds"
      @close="dialogsStore.closeAddToTagPhotos()"
    />

    <DialogAddToGallery
      v-if="dialogsStore.galleryAdd.show"
      :media-ids="dialogsStore.galleryAdd.mediaIds"
      @close="dialogsStore.closeAddToGallery()"
    />

    <DialogFolder v-if="watcherStore.dialogFolder"/>
    <DialogMediaInbox v-if="mediaInboxStore.dialog"/>
    <DialogWatchFolderRisk v-if="watchFolderRiskOpen"/>

    <DialogBrowseFolder
      v-if="operationsStore.moving.dialog"
      v-model="operationsStore.moving.dialog"
      path-input
      validate-exists
      show-native-picker
      :initial-path="operationsStore.moving.folderPath"
      @confirm="onMoveFolderConfirm"
    />

    <DialogBrowseFolder
      v-model="chooseLibraryFolderDialogOpen"
      library-chooser
      :header="t('empty_states.choose_library_folder')"
      :confirm-text="t('empty_states.choose_library_folder')"
      @confirm="onChooseLibraryFolderConfirm"
    />

    <DialogOrganizeMediaByTag v-if="operationsStore.create_folder_move_media.dialog"/>

    <DialogMigration v-if="operationsStore.migrationLowDb.dialog"/>

    <DialogScraper
      v-if="adultUiAvailable && dialogsStore.scraper.show"
      @close="dialogsStore.scraper.show = false"
    />

    <DialogCamGirlFinder
      v-if="adultUiAvailable && dialogsStore.camgirlFinder.show"
      @close="dialogsStore.closeCamGirlFinder()"
    />

    <DialogScraperMultiple
      v-if="adultUiAvailable && dialogsStore.scraperMultiple.show"
      @close="dialogsStore.scraperMultiple.show = false"
    />

    <DialogSceneScraper
      v-if="adultUiAvailable && dialogsStore.sceneScraper.show"
      @close="dialogsStore.sceneScraper.show = false"
    />

    <DialogSceneScraperMultiple
      v-if="adultUiAvailable && dialogsStore.sceneScraperMultiple.show"
      @close="dialogsStore.sceneScraperMultiple.show = false"
    />

    <DialogTmdbScraper
      v-if="tmdbUiAvailable && dialogsStore.tmdbScraper.show"
      @close="dialogsStore.tmdbScraper.show = false"
    />
    <DialogTmdbPersonScraper
      v-if="tmdbUiAvailable && dialogsStore.tmdbPersonScraper.show"
      @close="dialogsStore.tmdbPersonScraper.show = false"
    />

    <v-dialog
      v-model="dialogsStore.about.show"
      width="500"
      :z-index="2400"
    >
      <v-card rounded="xl">
        <DialogHeader
          :header="t('aboutApp.dialog_title')"
          icon="information-outline"
          closable
          @close="dialogsStore.about.show = false"
        />
        <v-card-text class="pa-2 pa-sm-4">
          <About/>
        </v-card-text>
      </v-card>
    </v-dialog>
    <LibraryKeyboardRating/>
  </div>
</template>

<script setup lang="ts">
import {defineAsyncComponent, computed, ref, onMounted, onBeforeUnmount, watch} from 'vue'
import {useAppStore} from '@/stores/app'
import {useDialogsStore} from '@/stores/dialogs'
import {useTasksStore} from '@/stores/tasks'
import {useWatcherStore} from '@/stores/watcher'
import {useMediaInboxStore} from '@/stores/mediaInbox'
import {useOperationsStore} from '@/stores/operations'
import {useItemsStore} from '@/stores/items'
import {usePluginsStore} from '@/stores/plugins'
import {useI18n} from 'vue-i18n'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import {useAppHotkeys} from '@/composable/useAppHotkeys'
import {useItemsPageCommands} from '@/composable/itemsPageCommands'
import {useBrowserLayoutHotkeys} from '@/composable/useBrowserLayoutHotkeys'
import {useItemsSelectionScope} from '@/composable/useItemsSelectionScope'
import {useItemsSelectionHotkeys} from '@/composable/useItemsSelectionHotkeys'
import LibraryKeyboardRating from '@/components/app/LibraryKeyboardRating.vue'
import useItemContextMenu from '@/composable/ItemContextMenu'
import {registerAppShellHandler, type AddMediaOptions} from '@/composable/appShell'
import {useChooseLibraryFolderDialog} from '@/composable/useChooseLibraryFolder'
import {useWatchFolderRiskGateState} from '@/composable/useWatchFolderRiskGate'
import {eventBus} from '@/utils/eventBus'
import {shouldKeepMediaAddingHost} from '@/utils/mediaAddingHost'
import {stashOpenTagsAdd} from '@/utils/tagsAddShell'
import type {OpenTagsAddWithNamesEvent} from '@shared/api/responses'
import type {MediaItem, Tag} from '@/types/stores'

// Async components
const DialogLogin = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogLogin.vue')
)
const DialogOnboarding = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogOnboarding.vue')
)
const DialogAdultOnboarding = defineAsyncComponent(() =>
  import('@mediachips/plugin-adult/components/DialogAdultOnboarding.vue')
)
const DialogLibraryProfileSuggest = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogLibraryProfileSuggest.vue')
)
const DialogDocumentation = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogDocumentation.vue')
)
const DialogLibraryActions = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogLibraryActions.vue')
)
const DialogFeedback = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogFeedback.vue')
)
const DialogVersionHistory = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogVersionHistory.vue')
)
const DialogChangelog = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogChangelog.vue')
)
const DialogMigration = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogMigration.vue')
)
const DialogKeyboardShortcuts = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogKeyboardShortcuts.vue')
)
const DialogMediaAdding = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogMediaAdding.vue')
)
const DialogError = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogError.vue')
)
const DialogPaywall = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogPaywall.vue')
)
const DialogProcess = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogProcess.vue')
)
const DialogScraper = defineAsyncComponent(() =>
  import('@mediachips/plugin-adult/components/DialogScraper.vue')
)
const DialogCamGirlFinder = defineAsyncComponent(() =>
  import('@mediachips/plugin-adult/components/DialogCamGirlFinder.vue')
)
const DialogScraperMultiple = defineAsyncComponent(() =>
  import('@mediachips/plugin-adult/components/DialogScraperMultiple.vue')
)
const DialogSceneScraper = defineAsyncComponent(() =>
  import('@mediachips/plugin-adult/components/DialogSceneScraper.vue')
)
const DialogSceneScraperMultiple = defineAsyncComponent(() =>
  import('@mediachips/plugin-adult/components/DialogSceneScraperMultiple.vue')
)
const DialogTmdbScraper = defineAsyncComponent(() =>
  import('@mediachips/plugin-tmdb/components/DialogTmdbScraper.vue')
)
const DialogTmdbPersonScraper = defineAsyncComponent(() =>
  import('@mediachips/plugin-tmdb/components/DialogTmdbPersonScraper.vue')
)
const DialogMediaAddingProcess = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogMediaAddingProcess.vue')
)
const TagsAdd = defineAsyncComponent(() =>
  import('@/components/app/appbar/elements/TagsAdd.vue')
)
const DialogOrganizeMediaByTag = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogOrganizeMediaByTag.vue')
)
const DialogMediaEditing = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogMediaEditing.vue')
)
const DialogFaceResults = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogFaceResults.vue')
)
const DialogEnrollmentQuality = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogEnrollmentQuality.vue')
)
const DialogTagEditing = defineAsyncComponent({
  loader: () => import('@/components/dialogs/DialogTagEditing.vue'),
  onError(error, _retry, fail) {
    console.error('Failed to load DialogTagEditing', error)
    fail()
  },
})
const DialogTagMerge = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogTagMerge.vue')
)
const DialogMediaMerge = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogMediaMerge.vue')
)
const DialogMediaCardActions = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogMediaCardActions.vue')
)

const DialogDuplicateReview = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogDuplicateReview.vue')
)
const DialogSimilarMediaWall = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogSimilarMediaWall.vue')
)
const DialogMediaTrash = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogMediaTrash.vue')
)
const DialogVideoConversion = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogVideoConversion.vue')
)
const DialogVideoUpscale = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogVideoUpscale.vue')
)
const DialogComicReader = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogComicReader.vue')
)
const DialogTextPreview = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogTextPreview.vue')
)
const DialogTagCategoryMerge = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogTagCategoryMerge.vue')
)
const DialogBulkEditingItems = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogBulkEditingItems.vue')
)
const DialogFolder = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogFolder.vue')
)
const DialogWatchFolderRisk = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogWatchFolderRisk.vue')
)
const DialogMediaInbox = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogMediaInbox.vue')
)
const DialogConfirm = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogConfirm.vue')
)
const DialogDetachCopies = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogDetachCopies.vue')
)
const DialogTagTrashConflict = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogTagTrashConflict.vue')
)
const DialogBrowseFolder = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogBrowseFolder.vue')
)
const DialogAddToTagPhotos = defineAsyncComponent(() =>
  import('@/components/tags/DialogAddToTagPhotos.vue')
)
const DialogAddToGallery = defineAsyncComponent(() =>
  import('@/components/galleries/DialogAddToGallery.vue')
)
const DialogPlaylistAdd = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogPlaylistAdd.vue')
)
const About = defineAsyncComponent(() =>
  import('@/components/app/About.vue')
)

const appStore = useAppStore()
const dialogsStore = useDialogsStore()
const tasksStore = useTasksStore()
const watcherStore = useWatcherStore()
const mediaInboxStore = useMediaInboxStore()
const operationsStore = useOperationsStore()
const itemsStore = useItemsStore()
const itemsPageCommands = useItemsPageCommands()
const pluginsStore = usePluginsStore()
const {t} = useI18n()
const { showShortcuts: showKeyboardShortcuts, openPlayerDocs: openPlayerHotkeyDocs } = useAppHotkeys()
useItemsSelectionScope()
useBrowserLayoutHotkeys()

function exitSelectMode() {
  itemsStore.clearSelection()
}

function onPlaylistAdded() {
  dialogsStore.closePlaylistAdd()
  eventBus.$emit('playlists:reload')
}

function openBulkEditFromHotkey() {
  if (itemsStore.selection.length === 0) return
  dialogsStore.bulkEditingItems = true
  itemsStore.isSelect = false
}

function openDeleteFromHotkey() {
  if (itemsStore.selection.length === 0) return
  const id = itemsStore.selection[0]
  const item = (itemsStore.entities.find((entry) => Number(entry.id) === Number(id))
    ?? itemsStore.entities[0]
    ?? {id: 0, name: ''}) as MediaItem | Tag
  const metaId = itemsStore.environment.meta_id
  const meta = metaId
    ? appStore.meta.find((entry) => entry.id === metaId) ?? null
    : null
  const {deleteItem} = useItemContextMenu(item, itemsStore.type, meta, true, null)
  deleteItem()
}


useItemsSelectionHotkeys({
  onExitSelect: exitSelectMode,
  onBulkEdit: openBulkEditFromHotkey,
  onDelete: openDeleteFromHotkey,
})

const addMediaDialogOpen = ref(false)
const addMediaInitialPaths = ref('')
const addMediaInitialBrowsePath = ref('')
const keepMediaAddingHost = computed(() => shouldKeepMediaAddingHost(tasksStore.mediaAdding))

const addMediaSource = ref<AddMediaOptions['source']>()

function openAddMediaDialog(options?: AddMediaOptions) {
  if (tasksStore.mediaAdding.active) {
    tasksStore.mediaAdding.dialogProcess = true
    return
  }
  void (async () => {
    const {useFreeLibraryGate} = await import('@/composable/useFreeLibraryGate')
    const gate = useFreeLibraryGate()
    if (!(await gate.ensureCanImportMedia())) return

    addMediaSource.value = options?.source
    addMediaInitialPaths.value = options?.paths || ''
    addMediaInitialBrowsePath.value = options?.browsePath || ''
    addMediaDialogOpen.value = true
  })()
}

watch(addMediaDialogOpen, (open) => {
  if (open) return
  addMediaInitialPaths.value = ''
  addMediaInitialBrowsePath.value = ''
})

let unregisterShowAddMediaDialog: (() => void) | null = null
let unregisterOpenTagsAddBridge: (() => void) | null = null

const mediaAddingProcessEverOpened = ref(false)
watch(() => tasksStore.mediaAdding.dialogProcess, (open) => {
  if (open) mediaAddingProcessEverOpened.value = true
}, {immediate: true})

/** Home/settings host TagsAdd only after the first open request. */
const tagsAddEverNeeded = ref(false)

function armTagsAddBridge() {
  unregisterOpenTagsAddBridge?.()
  if (tagsAddEverNeeded.value || itemsStore.type) {
    unregisterOpenTagsAddBridge = null
    return
  }
  unregisterOpenTagsAddBridge = registerAppShellHandler(
    'openTagsAddWithNames',
    (payload: OpenTagsAddWithNamesEvent | string[] | undefined) => {
      stashOpenTagsAdd(payload)
      tagsAddEverNeeded.value = true
      unregisterOpenTagsAddBridge?.()
      unregisterOpenTagsAddBridge = null
    },
  )
}

onMounted(() => {
  unregisterShowAddMediaDialog = registerAppShellHandler('showAddMediaDialog', openAddMediaDialog)
  armTagsAddBridge()
})

watch(
  () => Boolean(itemsStore.type),
  () => {
    if (itemsStore.type) {
      unregisterOpenTagsAddBridge?.()
      unregisterOpenTagsAddBridge = null
      return
    }
    armTagsAddBridge()
  },
)

onBeforeUnmount(() => {
  unregisterShowAddMediaDialog?.()
  unregisterShowAddMediaDialog = null
  unregisterOpenTagsAddBridge?.()
  unregisterOpenTagsAddBridge = null
})

const adultUiAvailable = computed(() =>
  pluginsStore.isAdultEnabled,
)

const tmdbUiAvailable = computed(() =>
  pluginsStore.enabledPluginIds.includes('mediachips.tmdb'),
)

const {open: chooseLibraryFolderDialogOpen, onConfirm: onChooseLibraryFolderConfirm} = useChooseLibraryFolderDialog()
const watchFolderRiskOpen = computed(() => useWatchFolderRiskGateState().open)

const closeApp = () => {
  if (window.electronAPI?.send) {
    // Lock-screen dismiss is an explicit exit, not minimize-to-tray.
    window.electronAPI.send("closeApp", {force: true})
  }
}

function closeConfirmDialog() {
  if (dialogsStore.confirm.busy) return
  dialogsStore.confirm.show = false
  dialogsStore.confirm.busy = false
  dialogsStore.confirm.action = null
  dialogsStore.confirm.checkBoxText = ''
  dialogsStore.confirm.checkBox = false
  dialogsStore.confirm.checkBox2Text = ''
  dialogsStore.confirm.checkBox2 = false
  dialogsStore.confirm.checkBox2RequiresPrimary = false
  dialogsStore.confirm.permanentText = ''
  dialogsStore.confirm.warnOriginalDeletion = false
  dialogsStore.confirm.variant = 'delete'
  dialogsStore.confirm.confirmText = ''
  dialogsStore.confirm.notice = ''
  dialogsStore.confirm.noticeActionText = ''
  dialogsStore.confirm.noticeAction = null
}

function runConfirmNoticeAction() {
  if (dialogsStore.confirm.busy) return
  const action = dialogsStore.confirm.noticeAction
  closeConfirmDialog()
  action?.()
}

function onDetachCopiesApplied() {
  // Detached copies change source/availability of the cards on screen.
  void itemsPageCommands.reloadItems()
}

async function runConfirmDialog() {
  if (dialogsStore.confirm.busy) return
  const action = dialogsStore.confirm.action
  if (typeof action !== 'function') {
    closeConfirmDialog()
    return
  }

  dialogsStore.confirm.busy = true
  try {
    await action()
    dialogsStore.confirm.busy = false
    closeConfirmDialog()
  } catch (error) {
    dialogsStore.confirm.busy = false
    console.error('Confirm action failed:', error)
  }
}

async function onMoveFolderConfirm(paths: string[]) {
  const path = paths[0]?.trim()
  if (!path) return
  operationsStore.moving.folderPath = path
  operationsStore.moving.dialog = false
  const revision = itemsStore.selectionRevision
  const result = await operationsStore.moveFiles()
  // Nothing was started, or the user has selected something else during a long move.
  if (!result || result.reason === 'busy' || revision !== itemsStore.selectionRevision) return
  // Files that stayed in place remain selected, so they can be checked or moved again.
  itemsStore.selection = result.notMovedIds ?? []
  itemsStore.isSelect = itemsStore.selection.length > 0
}
</script>
