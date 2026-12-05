import {ref, type Ref} from 'vue'
import {useAppStore} from '@/stores/app'
import {useTasksStore} from '@/stores/tasks'
import {typedApi} from '@/services/typedApi'
import {importRemoteFile, isRemoteMediaPath} from '@/services/foldersRemote'
import {setNotification} from '@/services/notificationService'
import {inferMediaTypeFromPaths} from '@/utils/mediaType'
import {canonicalizeFolderTagPath} from '@shared/libraryFolderBrowseUi'
import {folderBrowsePathKey, type PresenceFilter} from '@shared/unifiedFolderBrowse'
import type {MediaItem} from '@/types/stores'
import type {FsBrowseEntry} from '@/components/folders/FsBrowseEntry'

type Translate = (key: string, params?: Record<string, string | number>) => string

/**
 * Adds a file shown on the Folders page as "not in the library" when the user acts on it (add, edit, drop a tag),
 * and moves it from the pending list into the page's media list.
 */
export function usePendingFileIngest(options: {
  t: Translate
  media: Ref<MediaItem[]>
  pendingFiles: Ref<FsBrowseEntry[]>
  presenceFilter: Readonly<Ref<PresenceFilter>>
  /** The page's media list changed: keep the store's playlist and navigation in step. */
  onMediaChanged: (items: MediaItem[]) => void
}) {
  const {t, media, pendingFiles} = options
  const appStore = useAppStore()
  const tasksStore = useTasksStore()
  /** Paths being added right now, so their tiles can show progress. */
  const ingestingPaths = ref(new Set<string>())

  function markIngesting(path: string, on: boolean) {
    const next = new Set(ingestingPaths.value)
    if (on) next.add(path)
    else next.delete(path)
    ingestingPaths.value = next
  }

  async function loadMediaItemById(id: number): Promise<MediaItem | null> {
    try {
      const basics = await typedApi.getMediaBasics({ids: [id]})
      return ((basics.data.items || [])[0] as MediaItem | undefined) || null
    } catch {
      return null
    }
  }

  function adoptIndexedFile(filePath: string, item: MediaItem) {
    pendingFiles.value = pendingFiles.value.filter((entry) => entry.path !== filePath)
    // The "new files only" filter hides library media, so the added file just leaves the list.
    if (options.presenceFilter.value !== 'new' && !media.value.some((row) => Number(row.id) === Number(item.id))) {
      media.value = [...media.value, item]
    }
    options.onMediaChanged(media.value)
  }

  async function parseTagsForSilentAdd(filePath: string, mediaId: number) {
    if (!tasksStore.mediaAdding.is_parsing) return
    try {
      const parseResponse = await typedApi.parsePathTags({paths: [{path: filePath, mediaId}]})
      const vals = parseResponse.data || []
      if (vals.length) await typedApi.postTagsInMedia(vals)
    } catch (error) {
      console.error('Failed to parse tags for silent add', error)
    }
  }

  async function adoptById(filePath: string, id: number): Promise<MediaItem | null> {
    const item = await loadMediaItemById(id)
    if (item) adoptIndexedFile(filePath, item)
    return item
  }

  /** The library card for the file, adding it first when needed; null when it was not added. */
  async function ensureInLibrary(filePath: string): Promise<MediaItem | null> {
    const existing = media.value.find((item) => canonicalizeFolderTagPath(item.path) === canonicalizeFolderTagPath(filePath))
    if (existing) return existing

    const pending = pendingFiles.value.find((entry) => entry.path === filePath)
    if (pending?.mediaId) return loadMediaItemById(pending.mediaId)

    const {useFreeLibraryGate} = await import('@/composable/useFreeLibraryGate')
    if (!(await useFreeLibraryGate().ensureCanImportMedia())) return null

    markIngesting(filePath, true)
    try {
      if (isRemoteMediaPath(filePath)) {
        const imported = await importRemoteFile(filePath)
        return await adoptById(filePath, imported.id)
      }
      const mediaType = inferMediaTypeFromPaths([filePath], appStore.mediaTypes)
      const response = await typedApi.addMedia({
        path: filePath,
        type: mediaType || undefined,
        is_check_duplicates: Boolean(tasksStore.mediaAdding.is_check_duplicates),
      })
      if (response.status === 202) {
        const duplicateId = Number(response.data?.duplicate?.id)
        const duplicatePath = String(response.data?.duplicate?.path || '')
        setNotification({type: 'info', title: t('folders_browser.ensure_duplicate')})
        // The "duplicate" is this very file already in the library under another spelling of its path.
        const sameFile = Boolean(duplicatePath)
          && folderBrowsePathKey(duplicatePath) === folderBrowsePathKey(filePath)
        if (sameFile && Number.isFinite(duplicateId) && duplicateId > 0) return await adoptById(filePath, duplicateId)
        return null
      }
      const createdId = Number(response.data?.id)
      if (!Number.isFinite(createdId) || createdId <= 0) return null
      await parseTagsForSilentAdd(filePath, createdId)
      return await adoptById(filePath, createdId)
    } catch (error) {
      console.error('Failed to add file to library', error)
      setNotification({type: 'error', title: t('folders_browser.ensure_failed')})
      return null
    } finally {
      markIngesting(filePath, false)
    }
  }

  return {ingestingPaths, ensureInLibrary}
}
