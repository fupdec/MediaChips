import { defineStore } from 'pinia'
import { useAppStore } from '@/stores/app'
import { useItemsStore } from '@/stores/items'
import { useTasksStore } from '@/stores/tasks'
import { getCurrentMediaType } from '@/utils/mediaType'
import type { ProFeature } from '@/utils/proAccess'
import {
  BASE_MARK_TYPES,
  DEFAULT_BOOKMARK_ICON,
  FAVORITE_MARK_ICON,
  TAG_MARK_TYPE,
  normalizeMarkTime,
  resolveMarkEditIcon,
  resolveMarkEditType,
} from '@/utils/markAdding'
import type { MediaItem, Meta, Tag } from '@/types/stores'
import type { AssignedMeta } from '@shared/entities/meta'
import type { ValueInTagEntry } from '@shared/api/responses'
import type { Tab } from '@shared/entities/tab'
import type { MediaType } from '@/types/media'
import type { ScraperImageAssignment, ScraperMultiplePerformer } from '@mediachips/plugin-adult/types/scraper'
import type { SceneScraperBatchItem } from '@mediachips/plugin-adult/types/sceneScraper'
import type {LibraryProfileId, LibraryProfileSourceHint} from '@shared/libraryProfileScore'

export type LibraryProfileSuggestDialogPayload = {
  suggested: LibraryProfileId | null
  scores: Record<LibraryProfileId, number>
  reasons: string[]
  sampleSize: number
  mediaTotal: number
  recipes: Record<LibraryProfileId, {id: string; path: string}>
  sourceHint?: LibraryProfileSourceHint
}

export const useDialogsStore = defineStore('useDialogsStore', {
  state: () => ({
    documentation: false,
    /** Window that combines search conditions with bulk actions. */
    feedback: false,
    feedbackPreset: null as { subject?: string; message?: string } | null,
    versions: false,
    changelog: {
      show: false,
      title: '',
      entries: [] as Array<{
        id: string
        version: string
        name: string
        date?: string
        content: string
      }>,
      markSeenOnClose: false,
      seenVersion: '',
      /** Ids from WHATS_NEW_HIGHLIGHTS shown above the changelog. */
      highlightIds: [] as string[],
    },
    mediaCardAction: {
      kind: null as 'copies' | 'originals' | 'relink' | 'history' | 'metadata' | null,
      mediaIds: [] as number[],
      media: null as MediaItem | null,
      /** `originals` only: the file of the card to start with. */
      copyId: undefined as string | undefined,
    } as {
      kind: 'copies' | 'originals' | 'relink' | 'history' | 'metadata' | null
      mediaIds: number[]
      media: MediaItem | null
      /** `originals` only: the file of the card to start with. */
      copyId: string | undefined
      onRelinked?: () => void
    },
    mediaEditing: { show: false, media: null as MediaItem | null, mediaType: {} as Partial<MediaType> },
    faceResults: { show: false, media: null as MediaItem | null, taskId: null as string | null },
    enrollmentQuality: { show: false, metaId: null as number | null },
    tagEditing: { show: false, tag: null as Tag | null, meta: null as Meta | null, assigned: null as AssignedMeta[] | null, values: null as ValueInTagEntry[] | null },
    tagMerge: { show: false, tags: [] as Tag[], meta: null as Meta | null },
    tagReparent: { show: false, tag: null as Tag | null, meta: null as Meta | null },
    mediaMerge: { show: false, items: [] as MediaItem[], survivorId: null as number | null },
    duplicateReview: {
      show: false,
      duplicatesBy: null as string | null,
      mediaTypeId: null as number | null,
      mediaIds: null as number[] | null,
      filters: null as unknown[] | null,
      filtersJoin: null as 'and' | 'or' | null,
      /** Single-file mode: only duplicates of this media item. */
      targetMediaId: null as number | null,
      targetName: null as string | null,
      /** Bulk mode: only duplicates of these selected media items. */
      targetMediaIds: null as number[] | null,
    },
    /** Session choice shared by merge dialogs: keep unreadable files as backup copies without fingerprint checks. */
    mergeTrustUnavailable: false,
    similarWall: {
      show: false,
      seedId: null as number | null,
      mediaTypeId: null as number | null,
    },
    textPreview: {
      show: false,
      media: null as MediaItem | null,
    },
    comicReader: {
      show: false,
      media: null as MediaItem | null,
    },
    tagCategoryMerge: { show: false, categories: [] as Meta[] },
    bulkEditingItems: false,
    bulkMarkIds: [] as number[],
    markAdding: {
      show: false,
      editId: null as number | null,
      type: 'favorite',
      meta: {} as Partial<Meta>,
      time: null as number | null,
      end: null as number | null,
      text: '',
      icon: DEFAULT_BOOKMARK_ICON as string,
      tagId: null as number | null,
      color: '#e91e63',
      is_end_time_active: false,
      submitting: false,
      formKey: 0,
    },
    error: { show: false, text: null as string | null },
    confirm: {
      show: false,
      text: null as string | null,
      action: null as (() => unknown) | null,
      /** True while the confirm action is awaited; keeps the dialog open and disables buttons. */
      busy: false,
      /** 'delete' = destructive (red Delete). 'warning' = caution Confirm. 'confirm' = neutral Confirm. */
      variant: 'delete' as 'confirm' | 'delete' | 'warning',
      /** What the confirm button does ("Merge", "Update paths"); cleared when the dialog closes. */
      confirmText: '',
      checkBox: false,
      checkBoxText: '',
      checkBox2: false,
      checkBox2Text: '',
      checkBox2RequiresPrimary: false,
      permanentText: '',
      warnOriginalDeletion: false,
      /** Optional warning under the text with its own button; the button closes the dialog without confirming. */
      notice: '',
      noticeActionText: '',
      noticeAction: null as (() => void) | null,
    },
    /**
     * Bulk "detach copies by path prefix"; `mediaIds` limits it to those cards. `allExceptPrimary` skips the prefix and
     * detaches every copy but the primary one of each card.
     */
    detachCopies: { show: false, prefix: '', mediaIds: null as number[] | null, allExceptPrimary: false },
    playlistAdd: { show: false, mediaIds: [] as number[] },
    galleryAdd: { show: false, mediaIds: [] as number[] },
    /** "New gallery" dialog of the Galleries page, opened from the app bar. */
    galleryCreate: { show: false },
    tagPhotoAdd: { show: false, mediaIds: [] as number[] },
    process: { show: false, text: null as string | null },
    tabEditing: { show: false, tab: null as Tab | null },
    about: { show: false },
    onboarding: { show: false },
    adultOnboarding: { show: false },
    libraryProfileSuggest: {
      show: false,
      payload: null as LibraryProfileSuggestDialogPayload | null,
    },
    scraperConfig: { show: false },
    scraper: { show: false, images: [] as ScraperImageAssignment[], photoUrls: [] as string[] },
    camgirlFinder: {
      show: false,
      query: '',
      cropPath: null as string | null,
      tag: null as Tag | null,
      meta: null as Meta | null,
      faceId: null as number | null,
      clusterFaceIds: [] as number[],
      mediaId: null as number | null,
    },
    scraperMultiple: { show: false, performers: [] as ScraperMultiplePerformer[], progress: 0 },
    sceneScraper: { show: false, media: null as MediaItem | null },
    sceneScraperMultiple: { show: false, items: [] as SceneScraperBatchItem[], progress: 0 },
    tmdbScraper: { show: false, media: null as MediaItem | null },
    tmdbPersonScraper: {
      show: false,
      tag: null as Tag | null,
      meta: null as Meta | null,
    },
    mediaTrash: { show: false },
    tagTrashConflict: {
      show: false,
      tags: [] as Array<{id: number; name: string; metaId?: number | null}>,
      resolve: null as ((action: 'restore' | 'purge' | 'cancel') => void) | null,
    },
    videoConversion: { show: false, items: [] as MediaItem[] },
    /** `jobId` reopens a running or finished job; `items` are kept to adjust settings after a trial export. */
    videoUpscale: { show: false, items: [] as MediaItem[], jobId: null as string | null },
    paywall: { show: false, feature: null as ProFeature | null },
  }),
  actions: {
    openLibraryProfileSuggest(payload: LibraryProfileSuggestDialogPayload) {
      this.libraryProfileSuggest.payload = payload
      this.libraryProfileSuggest.show = true
    },
    closeLibraryProfileSuggest() {
      this.libraryProfileSuggest.show = false
      this.libraryProfileSuggest.payload = null
    },
    openPaywall(feature: ProFeature | null = null) {
      this.paywall.feature = feature
      this.paywall.show = true
    },
    closePaywall() {
      this.paywall.show = false
    },
    openVideoConversion(items: MediaItem[]) {
      this.videoConversion.items = items.map((item) => ({...item}))
      this.videoConversion.show = true
    },
    closeVideoConversion() {
      this.videoConversion.show = false
      this.videoConversion.items = []
    },
    openVideoUpscale(items: MediaItem[]) {
      this.videoUpscale.items = items.map((item) => ({...item}))
      this.videoUpscale.jobId = null
      this.videoUpscale.show = true
    },
    /** From the notifications: shows the job; the settings stay available only for the selection it was started from. */
    openVideoUpscaleJob(jobId: string, items: MediaItem[] = []) {
      if (this.videoUpscale.show && this.videoUpscale.jobId === jobId) return
      this.videoUpscale.items = items.map((item) => ({...item}))
      this.videoUpscale.jobId = jobId
      this.videoUpscale.show = true
    },
    closeVideoUpscale() {
      this.videoUpscale.show = false
      this.videoUpscale.items = []
      this.videoUpscale.jobId = null
    },
    openMediaTrash() {
      this.mediaTrash.show = true
    },
    closeMediaTrash() {
      this.mediaTrash.show = false
    },
    promptTagTrashConflict(
      tags: Array<{id: number; name: string; metaId?: number | null}>,
    ): Promise<'restore' | 'purge' | 'cancel'> {
      this.closeTagTrashConflict('cancel')
      return new Promise((resolve) => {
        this.tagTrashConflict.tags = tags
        this.tagTrashConflict.resolve = resolve
        this.tagTrashConflict.show = true
      })
    },
    closeTagTrashConflict(action: 'restore' | 'purge' | 'cancel' = 'cancel') {
      const resolve = this.tagTrashConflict.resolve
      this.tagTrashConflict.show = false
      this.tagTrashConflict.tags = []
      this.tagTrashConflict.resolve = null
      resolve?.(action)
    },
    editMedia(media: MediaItem | null, mediaType: MediaType | null = null) {
      const appStore = useAppStore()
      const itemsStore = useItemsStore()
      const resolvedMediaType = mediaType || getCurrentMediaType(
        appStore.mediaTypes,
        media?.mediaTypeId || itemsStore.environment?.media_type_id,
      )

      this.mediaEditing.show = true
      this.mediaEditing.media = media ? { ...media } : null
      this.mediaEditing.mediaType = (resolvedMediaType || {}) as Partial<MediaType>
    },
    openFaceResults(media: MediaItem | null, options: {taskId?: string | null} = {}) {
      this.faceResults.media = media ? { ...media } : null
      this.faceResults.taskId = options.taskId || null
      this.faceResults.show = true
    },
    closeFaceResults() {
      const taskId = this.faceResults.taskId
      this.faceResults.show = false
      this.faceResults.media = null
      this.faceResults.taskId = null
      if (taskId) {
        const tasksStore = useTasksStore()
        const task = tasksStore.list.find((item) => item.id === taskId)
        if (task && !task.done && typeof task.action === 'function') {
          task.action()
        }
        tasksStore.removeTask(taskId)
      }
    },
    openEnrollmentQuality(metaId: number | null = null) {
      this.enrollmentQuality.metaId = metaId != null && Number.isFinite(metaId) ? Number(metaId) : null
      this.enrollmentQuality.show = true
    },
    closeEnrollmentQuality() {
      this.enrollmentQuality.show = false
      this.enrollmentQuality.metaId = null
    },
    editTag(tag: Tag, meta: Meta) {
      this.tagEditing.tag = tag
      this.tagEditing.meta = meta
      this.tagEditing.show = true
    },
    openCamGirlFinder(options: {
      query?: string
      cropPath?: string | null
      tag?: Tag | null
      meta?: Meta | null
      faceId?: number | null
      clusterFaceIds?: number[]
      mediaId?: number | null
    } = {}) {
      this.camgirlFinder.query = String(options.query || '').trim()
      this.camgirlFinder.cropPath = options.cropPath ? String(options.cropPath) : null
      this.camgirlFinder.tag = options.tag ? {...options.tag} : null
      this.camgirlFinder.meta = options.meta ? {...options.meta} : null
      this.camgirlFinder.faceId = options.faceId != null && Number.isFinite(Number(options.faceId))
        ? Number(options.faceId)
        : null
      this.camgirlFinder.clusterFaceIds = Array.isArray(options.clusterFaceIds)
        ? options.clusterFaceIds.map(Number).filter((id) => Number.isFinite(id) && id > 0)
        : []
      this.camgirlFinder.mediaId = options.mediaId != null && Number.isFinite(Number(options.mediaId))
        ? Number(options.mediaId)
        : null
      this.camgirlFinder.show = true
    },
    closeCamGirlFinder() {
      this.camgirlFinder.show = false
      this.camgirlFinder.query = ''
      this.camgirlFinder.cropPath = null
      this.camgirlFinder.tag = null
      this.camgirlFinder.meta = null
      this.camgirlFinder.faceId = null
      this.camgirlFinder.clusterFaceIds = []
      this.camgirlFinder.mediaId = null
    },
    openTagMerge(tags: Tag[], meta: Meta) {
      this.tagMerge.tags = tags
      this.tagMerge.meta = meta
      this.tagMerge.show = true
    },
    closeTagMerge() {
      this.tagMerge.show = false
      this.tagMerge.tags = []
      this.tagMerge.meta = null
    },
    openTagReparent(tag: Tag, meta: Meta) {
      this.tagReparent.tag = tag
      this.tagReparent.meta = meta
      this.tagReparent.show = true
    },
    closeTagReparent() {
      this.tagReparent.show = false
      this.tagReparent.tag = null
      this.tagReparent.meta = null
    },
    openMediaMerge(items: MediaItem[], survivorId?: number | null) {
      this.mediaMerge.items = items
      this.mediaMerge.survivorId = survivorId == null ? null : Number(survivorId)
      this.mediaMerge.show = true
    },
    closeMediaMerge() {
      this.mediaMerge.show = false
      this.mediaMerge.items = []
      this.mediaMerge.survivorId = null
    },
    openDuplicateReview(options?: {
      duplicatesBy?: string | null
      mediaTypeId?: number | null
      mediaIds?: number[] | null
      filters?: unknown[] | null
      filtersJoin?: 'and' | 'or' | null
      targetMediaId?: number | null
      targetName?: string | null
      targetMediaIds?: number[] | null
    }) {
      const targetMediaId = Number(options?.targetMediaId)
      this.duplicateReview.targetMediaId = Number.isFinite(targetMediaId) && targetMediaId > 0 ? targetMediaId : null
      this.duplicateReview.targetName = options?.targetName || null
      this.duplicateReview.targetMediaIds = Array.isArray(options?.targetMediaIds)
        ? [...new Set(options.targetMediaIds.map(Number).filter((id) => Number.isFinite(id) && id > 0))]
        : null
      this.duplicateReview.duplicatesBy = options?.duplicatesBy ?? null
      this.duplicateReview.mediaTypeId = options?.mediaTypeId == null
        ? null
        : Number(options.mediaTypeId)
      this.duplicateReview.mediaIds = Array.isArray(options?.mediaIds)
        ? options.mediaIds.map(Number).filter((id) => Number.isFinite(id) && id > 0)
        : null
      this.duplicateReview.filters = Array.isArray(options?.filters)
        ? options.filters
        : null
      this.duplicateReview.filtersJoin = options?.filtersJoin === 'or' ? 'or' : (
        options?.filtersJoin === 'and' ? 'and' : null
      )
      this.duplicateReview.show = true
    },
    closeDuplicateReview() {
      this.duplicateReview.show = false
      this.duplicateReview.duplicatesBy = null
      this.duplicateReview.mediaTypeId = null
      this.duplicateReview.mediaIds = null
      this.duplicateReview.filters = null
      this.duplicateReview.filtersJoin = null
      this.duplicateReview.targetMediaId = null
      this.duplicateReview.targetName = null
      this.duplicateReview.targetMediaIds = null
    },
    openSimilarWall(options: {
      seedId: number
      mediaTypeId?: number | null
    }) {
      const seedId = Number(options.seedId)
      if (!Number.isFinite(seedId) || seedId <= 0) return
      this.similarWall.seedId = seedId
      this.similarWall.mediaTypeId = options.mediaTypeId == null
        ? null
        : Number(options.mediaTypeId)
      this.similarWall.show = true
    },
    setSimilarWallSeed(seedId: number) {
      const id = Number(seedId)
      if (!Number.isFinite(id) || id <= 0) return
      this.similarWall.seedId = id
    },
    closeSimilarWall() {
      this.similarWall.show = false
      this.similarWall.seedId = null
      this.similarWall.mediaTypeId = null
    },
    openTextPreview(media: MediaItem | null | undefined) {
      if (!media?.path) return
      this.textPreview.media = {...media}
      this.textPreview.show = true
    },
    closeTextPreview() {
      this.textPreview.show = false
      this.textPreview.media = null
    },
    openComicReader(media: MediaItem) {
      this.comicReader.media = {...media}
      this.comicReader.show = true
    },
    closeComicReader() {
      this.comicReader.show = false
      this.comicReader.media = null
    },
    openTagCategoryMerge(categories: Meta[]) {
      this.tagCategoryMerge.categories = categories
      this.tagCategoryMerge.show = true
    },
    closeTagCategoryMerge() {
      this.tagCategoryMerge.show = false
      this.tagCategoryMerge.categories = []
    },
    editTab(tab: Tab) {
      this.tabEditing.tab = tab
      this.tabEditing.show = true
    },
    showAbout() {
      this.about.show = true
    },
    openFeedback(preset?: { subject?: string; message?: string }) {
      this.feedbackPreset = preset || null
      this.feedback = true
    },
    createPlaylistForMedia(mediaIds: number | number[]) {
      this.playlistAdd.mediaIds = Array.isArray(mediaIds) ? mediaIds : [mediaIds]
      this.playlistAdd.show = true
    },
    openPlaylistAdd(mediaIds: number[] = []) {
      this.playlistAdd.mediaIds = mediaIds
      this.playlistAdd.show = true
    },
    openGalleryCreate() {
      this.galleryCreate.show = true
    },
    openAddToGallery(mediaIds: number[]) {
      this.galleryAdd.mediaIds = mediaIds
      this.galleryAdd.show = true
    },
    openAddToTagPhotos(mediaIds: number[]) {
      this.tagPhotoAdd.mediaIds = mediaIds
      this.tagPhotoAdd.show = true
    },
    closeAddToTagPhotos() {
      this.tagPhotoAdd.show = false
      this.tagPhotoAdd.mediaIds = []
    },
    closeAddToGallery() {
      this.galleryAdd.show = false
      this.galleryAdd.mediaIds = []
    },
    closePlaylistAdd() {
      this.playlistAdd.show = false
      this.playlistAdd.mediaIds = []
    },
    openMarkAdding({ time = 0, type = 'favorite' }: { time?: number; type?: string } = {}) {
      let normalizedType = type || 'favorite'
      if (normalizedType === 'scene') normalizedType = 'bookmark'
      if (normalizedType === 'meta') normalizedType = TAG_MARK_TYPE.value
      const preset = BASE_MARK_TYPES.find((item) => item.value === normalizedType)
        || (normalizedType === TAG_MARK_TYPE.value ? TAG_MARK_TYPE : null)

      this.markAdding.formKey += 1
      this.markAdding.editId = null
      this.markAdding.text = ''
      this.markAdding.icon = normalizedType === 'favorite' ? FAVORITE_MARK_ICON : DEFAULT_BOOKMARK_ICON
      this.markAdding.tagId = null
      this.markAdding.time = normalizeMarkTime(time)
      this.markAdding.type = normalizedType
      this.markAdding.end = null
      this.markAdding.is_end_time_active = false
      this.markAdding.submitting = false
      this.markAdding.meta = {}
      this.markAdding.color = preset?.color || '#fff'
      this.markAdding.show = true
    },
    openMarkEditing(mark: {
      id?: number | null
      type?: string | null
      text?: string | null
      icon?: string | null
      time?: number | null
      end?: number | null
      tagId?: number | null
      tag?: { id?: number | null; metaId?: number | null; color?: string | null } | null
      metaId?: number | null
      meta?: { id?: number | null } | null
    }) {
      const editId = Number(mark.id)
      if (!Number.isFinite(editId) || editId <= 0) return

      const normalizedType = resolveMarkEditType(mark)
      const preset = BASE_MARK_TYPES.find((item) => item.value === normalizedType)
        || (normalizedType === TAG_MARK_TYPE.value ? TAG_MARK_TYPE : null)
      const tagId = Number(mark.tagId ?? mark.tag?.id)
      const end = mark.end == null ? null : normalizeMarkTime(mark.end)
      const metaId = Number(mark.tag?.metaId ?? mark.metaId ?? mark.meta?.id)

      this.markAdding.formKey += 1
      this.markAdding.editId = editId
      this.markAdding.text = typeof mark.text === 'string' ? mark.text : ''
      this.markAdding.icon = resolveMarkEditIcon(mark)
      this.markAdding.tagId = Number.isFinite(tagId) && tagId > 0 ? tagId : null
      this.markAdding.time = normalizeMarkTime(mark.time)
      this.markAdding.end = end
      this.markAdding.is_end_time_active = end != null
      this.markAdding.type = normalizedType
      this.markAdding.submitting = false
      this.markAdding.meta = Number.isFinite(metaId) && metaId > 0 ? {id: metaId} : {}
      this.markAdding.color = preset?.color || mark.tag?.color || '#fff'
      this.markAdding.show = true
    },
    closeMarkAdding() {
      this.markAdding.show = false
      this.markAdding.submitting = false
      this.markAdding.editId = null
      this.markAdding.text = ''
      this.markAdding.icon = DEFAULT_BOOKMARK_ICON
      this.markAdding.tagId = null
    },
    setMarkAddingSubmitting(value: boolean) {
      this.markAdding.submitting = value
    },
  },
})

export default useDialogsStore
