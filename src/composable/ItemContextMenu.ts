import {computed} from 'vue'
import {getReadableFileSize} from '@/services/formatUtils'
import {typedApi} from '@/services/typedApi'
import {linkTagsInBatches} from '@/services/bulkTagLinks'
import {suggestTagsForMany} from '@/services/suggestTagsBatch'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {useSettingsStore} from '@/stores/settings'
import {useDialogsStore} from '@/stores/dialogs'
import {useOperationsStore} from '@/stores/operations'
import {useNotificationsStore} from '@/stores/notifications'
import {useTasksStore} from '@/stores/tasks'
import type {HeavyTaskKind} from '@shared/heavyTaskConflict'
import {useEventBus} from '@/utils/eventBus'
import {useItemsListSync} from '@/composable/itemsListSync'
import {reloadTagsCatalog, reloadTabsCatalog} from '@/composable/appCatalogs'
import {openTagPhotosViewer} from '@/composable/openTagPhotos'
import {useMoveTagsToCategory} from '@/composable/useMoveTagsToCategory'
import {applyTagColorFromMainImage, canPickTagColorFromImage} from '@/composable/tagColorFromMainImage'
import {flattenTagCategories} from '@/utils/tagCategoryTree'
import {chunkIds} from '@/utils/trashBatches'
import path from 'path-browserify'
import {
  getCurrentMediaType,
  getDefaultMediaTypeId,
  getMediaDeleteAssetFolder,
  isAudioMediaType,
  getMediaTypeKey,
  isImageMediaType,
  isVideoMediaType,
} from '@/utils/mediaType'
import {resolveOpenMediaKind} from '@/utils/openMediaKind'
import {openTextMedia} from '@/utils/openTextMedia'
import {openComic, setComicFinished} from '@/utils/openComic'
import {setNotification} from '@/services/notificationService'
import {notificationContext} from '@/utils/notificationContext'
import {refreshMediaFileInfoMany} from '@/services/mediaFileInfoService'
import {runFaceDetectionForMediaIds} from '@/composable/useFaceDetectionTask'
import {checkFileExists} from '@/services/fileService'
import {openPath} from '@/services/shellService'
import {clearExternalPlayingMedia, setExternalPlayingMedia} from '@/utils/nowPlayingMedia'
import {detectAppPlatform} from '@/composable/useAppPlatform'
import {copyToClipboard} from '@/utils/copyToClipboard'
import {parseFilePath} from '@/services/pathTagParser'
import translate, {type Locale} from '@/utils/translate'
import {resolveSelectedTags} from '@/utils/resolveSelectedTags'
import {resolveSelectedMediaItems} from '@/utils/resolveSelection'
import {useScraperStore} from '@mediachips/plugin-adult/stores/scraper'
import {useAutoScrapeBatch} from '@mediachips/plugin-adult/composables/useAutoScrapeBatch'
import {useAutoSceneScrapeBatch} from '@mediachips/plugin-adult/composables/useAutoSceneScrapeBatch'
import {useAutoStudioScrapeBatch} from '@mediachips/plugin-adult/composables/useAutoStudioScrapeBatch'
import {useSceneScraperStore} from '@mediachips/plugin-adult/stores/sceneScraper'
import {notifyPerformerAutoScrapeFailure} from '@mediachips/plugin-adult/services/performerScraperNotify'
import {autoScrapeStudioTag} from '@mediachips/plugin-adult/services/studioAutoScrape'
import {notifyStudioAutoScrapeFailure} from '@mediachips/plugin-adult/services/studioScraperNotify'
import {isStudioCategory} from '@mediachips/plugin-adult/utils/studioCategory'
import {useTmdbPersonAutoScrapeBatch} from '@mediachips/plugin-tmdb/composables/useTmdbPersonAutoScrapeBatch'
import {autoScrapeTmdbPersonTag} from '@mediachips/plugin-tmdb/services/tmdbPersonAutoScrape'
import {isAdultUiAvailable} from '@/services/adultFeatures'
import {isTmdbUiAvailable, isTmdbPersonCategory} from '@/services/tmdbFeatures'
import {isMediaPageItem, isTagPageItem, mediaPageItemPath, type PageItem} from '@/utils/pageItem'
import {useOpenMediaList} from '@/utils/openMediaList'
import {useSessionFocusStore} from '@/stores/sessionFocus'
import {useSessionFocusActions} from '@/composable/useSessionFocusActions'
import type { DeleteEntityOnePayload, ParsePathTagEntry } from '@shared/api/responses'
import type { ItemContextMenuEntry } from '@/types/itemsPage'
import {isPhoneWidth} from '@/utils/phoneWidth'
import {joinMenuGroups, normalizeMenuDividers} from '@/utils/menuDividers'
import type { MediaItem, Meta, Playlist, Tag } from '@/types/stores'
import {
  getZipArchivePath,
  zipArchiveBasename,
} from '@shared/zipPath'
import {notifyRequestError} from '@/services/requestErrorNotice'
import {runBulkDeleteJob} from '@/services/bulkDeleteJob'
import {addMediaToPlaylist as addToPlaylist, notifyPlaylistAdd} from '@/services/playlistAddMedia'

interface DeleteItemPayload extends DeleteEntityOnePayload {
  with_file: boolean
  delete_zip_gallery?: boolean
  delete_zip_file?: boolean
}

export interface ItemContextMenuOptions {
  reg?: boolean
  x?: number
  /** Force single-item menu/actions (e.g. global search results). */
  singleItem?: boolean
  /** Hide card-specific selection controls in the app bar menu. */
  selectionControls?: boolean
}

type ContextItem = PageItem
type MenuTranslate = (key: string, params?: Record<string, string | number>) => string
interface MediaMenuContext {
  select: boolean
  selectionEmpty: boolean
  selectedIds: () => number[]
  isVideo: boolean
  isAudio: boolean
  isImage: boolean
  pageItem: boolean
  missing: boolean
}

export default function useItemContextMenu(
  item: ContextItem,
  type: 'media' | 'tag' | string,
  meta: Meta | null | undefined,
  is_file_exists: boolean,
  _emitFn: unknown,
  options: ItemContextMenuOptions = {},
) {
  const store = useAppStore()
  const dialogsStore = useDialogsStore()
  const notificationsStore = useNotificationsStore()
  const operationsStore = useOperationsStore()
  const playlistsStore = useAppStore().playlists
  const itemsStore = useItemsStore()
  const settingsStore = useSettingsStore()
  const tasksStore = useTasksStore()
  const heavyBusy = (kind: HeavyTaskKind) => tasksStore.heavyConflict(kind) !== null
  /** Batch runs over several selected items take a heavy-task slot; a single item does not. */
  const batchHeavyBusy = (kind: HeavyTaskKind) => isSelectMode() && itemsStore.selection.length > 1 && heavyBusy(kind)

  const eventBus = useEventBus()
  const listSync = useItemsListSync()
  const {moveTagsToCategory} = useMoveTagsToCategory()
  const {openMediaList} = useOpenMediaList()
  const sessionFocusStore = useSessionFocusStore()
  const {applyFocusTagToMediaIds, applyTrayToItems, toggleInTray, addTagsToTray} = useSessionFocusActions()

  const scraperStore = useScraperStore()
  const sceneScraperStore = useSceneScraperStore()
  const { runForSelection } = useAutoScrapeBatch()
  const { runForSelection: runSceneScrapeForSelection, runForMedia: runSceneScrapeForMedia } = useAutoSceneScrapeBatch()
  const studioBatch = useAutoStudioScrapeBatch()
  const tmdbPersonBatch = useTmdbPersonAutoScrapeBatch()

  const isSelectMode = () => !options.singleItem && itemsStore.isSelect
  const isSingleTarget = () => !isSelectMode() || (itemsStore.selection.length === 1 && itemsStore.selection[0] === item.id)

  const currentMediaType = computed(() => {
    if (isMediaPageItem(item, type)) {
      return getCurrentMediaType(store.mediaTypes, item.mediaTypeId || itemsStore.environment?.media_type_id)
    }
    return getCurrentMediaType(store.mediaTypes, itemsStore.environment?.media_type_id)
  })

  const getContextMenu = (): ItemContextMenuEntry[] => {
    const locale = settingsStore.locale as Locale
    const t = (key: string, params: Record<string, string | number> = {}) => translate(key, params, locale)
    if (type === 'media') {
      return normalizeMenuDividers([...getMediaContextMenu(t), {type: 'divider'}, ...getMenuTail(t)])
    }

    const contextMenu: ItemContextMenuEntry[] = []
    const canAutoScrape = type === 'tag'
      && isAdultUiAvailable()
      && Boolean(meta?.scraper)
    const canStudioAutoScrape = type === 'tag'
      && isAdultUiAvailable()
      && isStudioCategory(meta, itemsStore.sortedAssigned)
    const canTmdbPersonAutoScrape = type === 'tag'
      && isTmdbUiAvailable()
      && isTmdbPersonCategory(meta, itemsStore.sortedAssigned)

    if (!isSelectMode()) {
      contextMenu.push({
        name: t('common.edit'),
        type: 'item',
        icon: 'pencil',
        action: editItem,
      })

      if (type === 'tag' && isTagPageItem(item, type) && meta) {
        const colorTarget = {tagId: item.id, metaId: meta.id, colorsEnabled: meta.color}
        if (canPickTagColorFromImage(colorTarget, store.dbPath)) {
          contextMenu.push({
            name: t('meta.settings.color_from_image'),
            type: 'item',
            icon: 'eyedropper',
            action: () => {
              void applyTagColorFromMainImage(
                colorTarget,
                store.dbPath,
                t,
                () => listSync.getItemsFromDb({ids: [item.id], type: 'tag'}),
              )
            },
          })
        }
        contextMenu.push({
          name: t('tags.photos_quick_view'),
          type: 'item',
          icon: 'image-multiple-outline',
          action: () => {
            void openTagPhotosViewer({dbPath: store.dbPath, metaId: meta.id, tagId: item.id, t}).then((shown) => {
              if (!shown) setNotification({type: 'info', text: t('tags.photos_empty_quick')})
            })
          },
        })
        contextMenu.push({
          name: t('common.duplicate'),
          type: 'item',
          icon: 'content-duplicate',
          action: duplicateTagItem,
        })
        const inTray = sessionFocusStore.hasTag(Number(item.id))
        contextMenu.push({
          name: inTray ? t('session_focus.remove_from_tray') : t('session_focus.add_to_tray'),
          type: 'item',
          icon: inTray ? 'bullseye-arrow' : 'bullseye',
          action: () => {
            toggleInTray({
              tagId: Number(item.id),
              metaId: Number(meta.id),
              name: String(item.name || ''),
              icon: meta.icon ? String(meta.icon) : null,
              color: item.color ? String(item.color) : null,
            })
          },
        })
      }
    } else {
      contextMenu.push({
        name: t('context_menu.bulk_edit'),
        type: 'item',
        icon: 'pencil-plus',
        disabled: itemsStore.selection.length === 0,
        action: () => {
          dialogsStore.bulkEditingItems = true
          itemsStore.isSelect = false
        },
      })

      if (type === 'tag' && sessionFocusStore.isActive) {
        contextMenu.push({
          name: t('session_focus.apply_all_menu', {count: sessionFocusStore.tags.length}),
          type: 'item',
          icon: 'bullseye-arrow',
          disabled: itemsStore.selection.length === 0,
          action: () => {
            void applyTrayToItems([...itemsStore.selection], 'tag')
          },
        })
      }

      if (type === 'tag') {
        contextMenu.push({
          name: t('context_menu.open_in_new_tabs', {count: itemsStore.selection.length}),
          type: 'item',
          icon: 'tab-plus',
          disabled: itemsStore.selection.length === 0,
          action: () => {
            void openSelectedInNewTabs()
          },
        })
      }

      if (type === 'tag' && meta) {
        contextMenu.push({
          name: t('session_focus.add_to_tray'),
          type: 'item',
          icon: 'bullseye',
          disabled: itemsStore.selection.length === 0,
          action: () => {
            const selected = resolveSelectedTags([...itemsStore.selection])
            addTagsToTray(selected.map((entry) => ({
              tagId: Number(entry.id),
              metaId: Number(entry.metaId || meta.id),
              name: String(entry.name || ''),
              icon: meta.icon ? String(meta.icon) : null,
              color: entry.color ? String(entry.color) : null,
            })))
          },
        })
      }

      if (type === 'tag' && meta) {
        contextMenu.push({
          name: t('context_menu.merge_tags'),
          type: 'item',
          icon: 'set-merge',
          disabled: itemsStore.selection.length < 2,
          action: openTagMerge,
        })
      }

      if (canAutoScrape) {
        contextMenu.push({
          name: t('context_menu.bulk_auto_scrape'),
          type: 'item',
          icon: 'cloud-download',
          disabled: itemsStore.selection.length === 0 || scraperStore.autoScrapeInProgress || heavyBusy('scraperBatch'),
          action: () => {
            if (!meta) return
            void runForSelection(meta)
          },
        })
      }

      if (canStudioAutoScrape) {
        contextMenu.push({
          name: t('context_menu.bulk_auto_scrape'),
          type: 'item',
          icon: 'cloud-download',
          disabled: itemsStore.selection.length === 0 || studioBatch.isInProgress() || heavyBusy('studioScraperBatch'),
          action: () => {
            if (!meta) return
            void studioBatch.runForSelection(meta)
          },
        })
      }

      if (canTmdbPersonAutoScrape) {
        contextMenu.push({
          name: t('context_menu.bulk_tmdb_auto_scrape'),
          type: 'item',
          icon: 'movie-search-outline',
          disabled: itemsStore.selection.length === 0 || tmdbPersonBatch.isInProgress() || heavyBusy('tmdbPersonBatch'),
          action: () => {
            if (!meta) return
            void tmdbPersonBatch.runForSelection(meta)
          },
        })
      }
    }

    if (type === 'tag') {
      const currentMetaId = Number(
        meta?.id
          ?? (isTagPageItem(item, type) ? item.metaId : 0),
      )
      const targetCategories = flattenTagCategories(store.meta || [])
        .filter((row) => !row.isGroup && Number(row.meta.id) !== currentMetaId)
        .map((row) => row.meta)

      if (targetCategories.length > 0) {
        contextMenu.push({
          name: t('context_menu.move_to_tag_category'),
          type: 'menu',
          icon: 'folder-move',
          disabled: isSelectMode() && itemsStore.selection.length === 0,
          menu: targetCategories.map((category: Meta) => ({
            name: String(category.name ?? ''),
            type: 'item',
            icon: String(category.icon || 'tag').replace(/^mdi-/, ''),
            action: () => {
              moveTagsToCategoryAction(Number(category.id), String(category.name ?? ''))
            },
          })),
        })
      }

      if (!isSelectMode()) {
        if (canAutoScrape && isTagPageItem(item, type) && meta) {
          contextMenu.push({
            name: t('context_menu.auto_scrape'),
            type: 'item',
            icon: 'cloud-download',
            disabled: scraperStore.autoScrapeInProgress,
            action: () => {
              void autoScrapeSingleTag()
            },
          })
        }

        if (canStudioAutoScrape && isTagPageItem(item, type) && meta) {
          contextMenu.push({
            name: t('context_menu.auto_scrape'),
            type: 'item',
            icon: 'cloud-download',
            disabled: studioBatch.isInProgress(),
            action: () => {
              void autoScrapeSingleStudio()
            },
          })
        }

        if (canTmdbPersonAutoScrape && isTagPageItem(item, type) && meta) {
          contextMenu.push({
            name: t('context_menu.tmdb_auto_scrape'),
            type: 'item',
            icon: 'movie-search-outline',
            disabled: tmdbPersonBatch.isInProgress(),
            action: () => {
              void autoScrapeSingleTmdbPerson()
            },
          })
        }

        contextMenu.push({type: 'divider'})
        contextMenu.push({
          name: t('context_menu.open_in_new_tab'),
          type: 'item',
          icon: 'tab',
          action: openNewTab,
        })
        contextMenu.push({type: 'divider'})
      }
    }

    if (!isSelectMode() && isTagPageItem(item, type)) {
      contextMenu.push({type: 'divider'})
      contextMenu.push({
        name: t('context_menu.copy_name'),
        type: 'item',
        icon: 'content-copy',
        action: copyItemName,
      })
    }

    contextMenu.push({type: 'divider'}, ...getMenuTail(t))
    return normalizeMenuDividers(contextMenu)
  }

  /** Select toggle (card menus only) and Delete: the end of every item menu. */
  const getMenuTail = (t: MenuTranslate): ItemContextMenuEntry[] => {
    const tail: ItemContextMenuEntry[] = []
    if (!options.singleItem && options.selectionControls !== false) {
      const isSelected = itemsStore.selection.includes(item.id)
      tail.push({
        name: isSelected ? t('appbar.buttons.unselect') : t('appbar.buttons.select'),
        icon: isSelected ? 'checkbox-blank-outline' : 'checkbox-marked-outline',
        type: 'item',
        action: (event?: unknown) => toggleSelect(event as MouseEvent),
      })
      tail.push({type: 'divider'})
    }
    tail.push({
      name: t('common.delete'),
      type: 'item',
      icon: 'delete',
      color: 'red',
      disabled: isSelectMode() && itemsStore.selection.length === 0,
      action: deleteItem,
    })
    return tail
  }

  /**
   * Media menu. Entries that act on the same thing sit together: open, the card's data, similar cards, the file.
   * Frequent actions stay at the top level; rare ones go into a submenu next to their relatives. One card and a
   * selection share the groups and their order: a selection only drops entries that act on one card and swaps Edit
   * for Bulk edit.
   */
  const getMediaContextMenu = (t: MenuTranslate): ItemContextMenuEntry[] => {
    const select = isSelectMode()
    const mediaType = currentMediaType.value
    const ctx: MediaMenuContext = {
      select: select && !isSingleTarget(),
      selectionEmpty: select && itemsStore.selection.length === 0,
      selectedIds: () => select ? [...itemsStore.selection] : [item.id],
      isVideo: isVideoMediaType(mediaType),
      isAudio: isAudioMediaType(mediaType),
      isImage: isImageMediaType(mediaType),
      pageItem: isMediaPageItem(item, type),
      missing: isSingleTarget() && !is_file_exists,
    }
    if (ctx.isImage && ctx.pageItem && isPhoneWidth()) return getImagePhoneMenu(t, ctx)
    return joinMenuGroups([
      isSingleTarget() ? getMediaOpenGroup(t, ctx) : [],
      getMediaEditGroup(t, ctx),
      getMediaSimilarGroup(t, ctx),
      getMediaFileGroup(t, ctx),
    ])
  }

  const openCardAction = (kind: 'copies' | 'originals' | 'relink' | 'history' | 'metadata', select: boolean) => {
    if (!isMediaPageItem(item, type)) return
    const mediaIds = select ? [...itemsStore.selection] : [item.id]
    if (!mediaIds.length) return
    dialogsStore.mediaCardAction = {kind, mediaIds, media: item, copyId: undefined}
  }

  const menuItem = (name: string, icon: string, action: () => unknown, disabled = false): ItemContextMenuEntry =>
    ({name, type: 'item', icon, disabled, action})

  /** A submenu that would hold a single entry shows that entry instead. */
  const submenu = (name: string, icon: string, entries: ItemContextMenuEntry[]): ItemContextMenuEntry[] => {
    const items = entries.filter(entry => entry.type !== 'divider')
    if (!items.length) return []
    if (items.length === 1) return items
    return [{name, type: 'menu', icon, menu: entries}]
  }

  /** The image menu of phones: opening and editing on top, the rest in expandable groups to fit the screen. */
  const getImagePhoneMenu = (t: MenuTranslate, ctx: MediaMenuContext): ItemContextMenuEntry[] => {
    const [open, ...openFile] = isSingleTarget() ? getMediaOpenGroup(t, ctx) : []
    return joinMenuGroups([
      [...(open ? [open] : []), ...getMediaEditActions(t, ctx)],
      [
        ...submenu(t('context_menu.add_to_menu'), 'image-plus', getImageCollections(t, ctx)),
        ...submenu(t('context_menu.tags_metadata_menu'), 'tag-outline', [
          ...getMediaAutoFill(t, ctx),
          ...getMediaMetadata(t, ctx),
        ]),
        ...submenu(t('context_menu.similar_duplicates_menu'), 'image-search-outline', getMediaSimilarGroup(t, ctx)),
        ...submenu(t('context_menu.file_group_menu'), 'file-outline', [...openFile, ...getMediaFileGroup(t, ctx)]),
      ],
    ])
  }

  const getMediaOpenGroup = (t: MenuTranslate, ctx: MediaMenuContext): ItemContextMenuEntry[] => {
    // A card whose file is gone cannot be opened: offer to find the file instead of disabled play entries.
    if (ctx.missing && ctx.pageItem) {
      return [menuItem(t('media.relink.locate'), 'file-link-outline', () => openCardAction('relink', false))]
    }
    const group: ItemContextMenuEntry[] = []
    const mediaType = currentMediaType.value

    if (ctx.isVideo || ctx.isAudio) {
      group.push(menuItem(t('common.play'), 'play-circle', () => play()))
      const openWith = [menuItem(t('context_menu.external_player'), 'open-in-new', () => play(true))]
      if (ctx.isVideo) {
        openWith.push(menuItem(t('context_menu.mpv'), 'play-box', () => { void openInExternalPlayer('mpv') }))
        if (detectAppPlatform().isMac) {
          openWith.push(menuItem(t('context_menu.iina'), 'play-box-outline', () => { void openInExternalPlayer('iina') }))
        }
      }
      group.push(...submenu(t('context_menu.open_with'), 'open-in-new', openWith))
    }

    if (resolveOpenMediaKind(mediaType) === 'view-image') {
      group.push(menuItem(t('context_menu.view_image'), 'image-search', () => {
        if (isMediaPageItem(item, type)) itemsStore.viewImage({image: item})
      }))
      group.push(menuItem(t('context_menu.open_image_file'), 'file-image', () => {
        openPath(mediaPageItemPath(item, type))
      }))
    }

    if (resolveOpenMediaKind(mediaType) === 'read-comic' && isMediaPageItem(item, type)) {
      const finished = Boolean(Number(item.comicFinished))
      const started = !finished && Number(item.currentPage) > 0
      group.push(menuItem(t(started ? 'comics.continue_reading' : 'comics.read'), 'book-open-page-variant-outline', () => {
        openComic(item)
      }))
      group.push(finished || started
        ? menuItem(t('comics.mark_unread'), 'book-remove-outline', () => { void setComicFinished(item, false) })
        : menuItem(t('comics.mark_read'), 'book-check-outline', () => { void setComicFinished(item, true) }))
      group.push(menuItem(t('comics.open_external'), 'open-in-new', () => { void openPath(mediaPageItemPath(item, type)) }))
    }

    const path = mediaPageItemPath(item, type)
    const textKind = resolveOpenMediaKind(mediaType, {path})
    if (textKind === 'open-path' || textKind === 'preview-text') {
      if (textKind === 'preview-text') {
        group.push(menuItem(t('context_menu.preview_text_file'), 'eye', () => {
          openTextMedia({...item, path} as MediaItem)
        }))
      }
      const label = getMediaTypeKey(mediaType) === 'file' ? t('media.type.open_file') : t('context_menu.open_text_file')
      group.push(menuItem(label, 'file-document-outline', () => {
        openTextMedia({...item, path} as MediaItem, {forceExternal: true})
      }))
    }
    return group
  }

  const getMediaEditActions = (t: MenuTranslate, ctx: MediaMenuContext): ItemContextMenuEntry[] => {
    const {select, selectionEmpty, selectedIds} = ctx
    const group: ItemContextMenuEntry[] = [select
      ? menuItem(t('context_menu.bulk_edit'), 'pencil-plus', () => {
        dialogsStore.bulkEditingItems = true
        itemsStore.isSelect = false
      }, selectionEmpty)
      : menuItem(t('common.edit'), 'pencil', editItem)]

    // Focus mode exists for quick manual tagging, so its action stays one click away.
    if (sessionFocusStore.isActive) {
      group.push(menuItem(
        sessionFocusStore.tags.length === 1
          ? t('session_focus.apply_menu', {name: sessionFocusStore.tag?.name || ''})
          : t('session_focus.apply_all_menu', {count: sessionFocusStore.tags.length}),
        'bullseye-arrow',
        () => applyFocusTagToMediaIds(selectedIds()),
        selectionEmpty,
      ))
    }
    return group
  }

  const getImageCollections = (t: MenuTranslate, {selectedIds, selectionEmpty}: MediaMenuContext): ItemContextMenuEntry[] => [
    menuItem(t('galleries.add_to_gallery'), 'image-album', () => {
      dialogsStore.openAddToGallery(selectedIds())
    }, selectionEmpty),
    menuItem(t('tags.photos_add_to_tag'), 'account-box-outline', () => {
      dialogsStore.openAddToTagPhotos(selectedIds())
    }, selectionEmpty),
  ]

  /** The card's data: editing, automatic filling, history, and the collections the card belongs to. */
  const getMediaEditGroup = (t: MenuTranslate, ctx: MediaMenuContext): ItemContextMenuEntry[] => {
    const {selectionEmpty, selectedIds} = ctx
    const group = getMediaEditActions(t, ctx)

    if (ctx.isVideo || ctx.isAudio) {
      const menuPlaylists: ItemContextMenuEntry[] = [
        menuItem(t('playlists.create_playlist'), 'playlist-plus', () => {
          dialogsStore.createPlaylistForMedia(selectedIds())
        }),
      ]
      if ((playlistsStore || []).length > 0) {
        menuPlaylists.push({type: 'divider'})
        menuPlaylists.push(...(playlistsStore || []).map((playlist: Playlist) =>
          menuItem(String(playlist.name ?? ''), 'plus', () => addMediaToPlaylist(item.id, playlist.id))))
      }
      group.push({
        name: t('playlists.add_to_playlist'),
        type: 'menu',
        icon: 'playlist-plus',
        menu: menuPlaylists,
        disabled: selectionEmpty,
      })
    }

    if (ctx.isImage) group.push(...getImageCollections(t, ctx))
    group.push(...submenu(t('context_menu.auto_fill'), 'auto-fix', getMediaAutoFill(t, ctx)))
    group.push(...submenu(t('context_menu.metadata_menu'), 'database-outline', getMediaMetadata(t, ctx)))
    return group
  }

  /** Everything that fills tags and marks from the path, similar cards, the picture or an online database. */
  const getMediaAutoFill = (t: MenuTranslate, ctx: MediaMenuContext): ItemContextMenuEntry[] => {
    const {select, selectionEmpty} = ctx
    const autoFill: ItemContextMenuEntry[] = [
      menuItem(t('context_menu.parse_tags_in_path'), 'text-box-search', parseMetadata, selectionEmpty),
    ]
    if (ctx.isVideo) {
      if (ctx.pageItem) {
        autoFill.push(menuItem(t('context_menu.apply_tags_from_similar'), 'tag-plus-outline', applyTagsFromSimilar, selectionEmpty))
      }
      autoFill.push(menuItem(
        t('context_menu.detect_faces'),
        'face-recognition',
        detectFacesForSelection,
        ctx.missing || selectionEmpty || batchHeavyBusy('faceDetection'),
      ))
      autoFill.push(menuItem(
        t('context_menu.generate_chapters'),
        'bookmark-multiple-outline',
        generateChaptersForSelection,
        ctx.missing || selectionEmpty || batchHeavyBusy('autoChapters'),
      ))
      if (isAdultUiAvailable()) {
        if (select) {
          autoFill.push(menuItem(
            t('context_menu.bulk_auto_scrape_scenes'),
            'cloud-download',
            () => runSceneScrapeForSelection(),
            selectionEmpty || sceneScraperStore.autoScrapeInProgress || heavyBusy('sceneScraperBatch'),
          ))
        } else if (ctx.pageItem) {
          autoFill.push(menuItem(
            t('context_menu.auto_scrape_scene'),
            'cloud-download',
            () => autoScrapeSingleScene(),
            sceneScraperStore.autoScrapeInProgress,
          ))
        }
      }
    }
    return autoFill
  }

  const getMediaMetadata = (t: MenuTranslate, {pageItem, select, selectionEmpty}: MediaMenuContext): ItemContextMenuEntry[] => {
    if (!pageItem) return []
    const metadata: ItemContextMenuEntry[] = []
    if (isSingleTarget()) metadata.push(menuItem(t('change_history.title'), 'history', () => openCardAction('history', select)))
    metadata.push(menuItem(t('metadata_transfer.title'), 'database-export-outline', () => openCardAction('metadata', select), selectionEmpty))
    return metadata
  }

  const getMediaSimilarGroup = (t: MenuTranslate, ctx: MediaMenuContext): ItemContextMenuEntry[] => {
    if (!ctx.pageItem) return []
    const group: ItemContextMenuEntry[] = []

    // "Find similar" is seeded by one card, so a selection does not offer it (it would ignore the selection).
    if (isSingleTarget()) {
      const similarMenu: ItemContextMenuEntry[] = []
      if (ctx.isVideo) similarMenu.push(menuItem(t('context_menu.more_like_this'), 'image-search-outline', openMoreLikeThis))
      if (ctx.isVideo || ctx.isImage) similarMenu.push(menuItem(t('context_menu.semantically_similar'), 'brain', openSemanticallySimilar))
      if (ctx.isVideo) similarMenu.push(menuItem(t('context_menu.play_similar_radio'), 'radio-tower', playSimilarRadio, ctx.missing))
      if (similarMenu.length) {
        group.push(...submenu(t('context_menu.find_similar'), 'compare', similarMenu))
      }
    }

    // One entry using the shared similarity policy (exact copies, pending, other versions).
    // Legacy per-field modes (path / size / fingerprint / visual hash) stay in the app bar and Settings.
    // While multi-selecting two or more cards, the whole selection is checked; otherwise the seed is the right-clicked item.
    group.push(menuItem(t('context_menu.find_duplicates'), 'content-duplicate', () =>
      ctx.select ? findDuplicatesOfSelection('similarity') : findDuplicatesOfItem('similarity'), ctx.selectionEmpty))

    if (ctx.select && itemsStore.selection.length >= 2) {
      group.push(menuItem(t('context_menu.merge_media'), 'set-merge', openMediaMerge, itemsStore.selection.length < 2))
    }
    return group
  }

  /** The file itself: copying its name or path, where it is, moving it, and rare file operations. */
  const getMediaFileGroup = (t: MenuTranslate, ctx: MediaMenuContext): ItemContextMenuEntry[] => {
    const {select, selectionEmpty, missing} = ctx
    const group: ItemContextMenuEntry[] = []

    if (ctx.pageItem) {
      group.push(...submenu(t('context_menu.copy_menu'), 'content-copy', [
        menuItem(t(isSingleTarget() ? 'context_menu.copy_title' : 'context_menu.copy_titles'), 'content-copy', () => copyMediaValues('title'), selectionEmpty),
        menuItem(t(isSingleTarget() ? 'context_menu.copy_filename' : 'context_menu.copy_filenames'), 'content-copy', () => copyMediaValues('filename'), selectionEmpty || (isSingleTarget() && !mediaPageItemPath(item, type))),
        menuItem(t(isSingleTarget() ? 'context_menu.copy_full_path' : 'context_menu.copy_paths'), 'content-copy', () => copyMediaValues('path'), selectionEmpty || (isSingleTarget() && !mediaPageItemPath(item, type))),
      ]))
    }
    if (isSingleTarget()) {
      group.push(menuItem(t('context_menu.open_files_folder'), 'folder-open', () => {
        openPath(mediaPageItemPath(item, type), true)
      }, missing))
    }
    group.push(menuItem(t(isSingleTarget() ? 'context_menu.move_file_to' : 'context_menu.move_files_to'), 'file-move', moveTo, selectionEmpty || missing || operationsStore.moving.active))

    const fileMenu: ItemContextMenuEntry[] = [menuItem(t('context_menu.organize_by_tag'), 'folder-plus', organizeFolderByTag, selectionEmpty || missing)]
    if (ctx.pageItem) {
      if (isSingleTarget()) fileMenu.push(menuItem(t('copies.title'), 'file-multiple-outline', () => openCardAction('copies', select)))
      fileMenu.push(menuItem(t('media.detach_copies.all_menu'), 'link-variant-off', () => detachAllCopies(ctx.selectedIds()), selectionEmpty))
      fileMenu.push(menuItem(t('originals.title'), 'file-cog-outline', () => openCardAction('originals', select), selectionEmpty))
      if (isSingleTarget() && !missing) fileMenu.push(menuItem(t('media.relink.locate'), 'file-link-outline', () => openCardAction('relink', select)))
    }
    fileMenu.push(menuItem(t('context_menu.update_file_info'), 'file-sync-outline', updateFileInfo, missing || selectionEmpty))
    if (ctx.isVideo) {
      fileMenu.push({type: 'divider'})
      fileMenu.push(menuItem(t('context_menu.convert_video'), 'sync', openVideoConversion, missing || selectionEmpty))
      if (ctx.pageItem) fileMenu.push(menuItem(t('context_menu.upscale_video'), 'image-auto-adjust', openVideoUpscale, missing || selectionEmpty))
    }
    group.push(...submenu(t(isSingleTarget() ? 'context_menu.file_menu' : 'context_menu.files_menu'), 'file-document-multiple-outline', fileMenu))
    return group
  }

  /** Opens the detach preview for these cards, keeping only each card's primary copy. */
  const detachAllCopies = (mediaIds: number[]): void => {
    if (!mediaIds.length) return
    dialogsStore.detachCopies.prefix = ''
    dialogsStore.detachCopies.mediaIds = [...mediaIds]
    dialogsStore.detachCopies.allExceptPrimary = true
    dialogsStore.detachCopies.show = true
  }

  const editItem = (): void => {
    if (isMediaPageItem(item, type)) {
      dialogsStore.editMedia(item, currentMediaType.value)
    } else if (isTagPageItem(item, type) && meta) {
      dialogsStore.editTag(item, meta)
    }
  }

  const findDuplicatesOfItem = (mode: string): void => {
    if (!isMediaPageItem(item, type)) return
    const mediaTypeId = Number(item.mediaTypeId || itemsStore.environment?.media_type_id)
    const itemPath = mediaPageItemPath(item, type)
    dialogsStore.openDuplicateReview({
      mediaTypeId: Number.isFinite(mediaTypeId) && mediaTypeId > 0 ? mediaTypeId : null,
      duplicatesBy: mode,
      targetMediaId: Number(item.id),
      targetName: item.name || (itemPath ? path.basename(itemPath) : null),
    })
  }

  const findDuplicatesOfSelection = async (mode: string): Promise<void> => {
    if (!isMediaPageItem(item, type)) return
    const targetMediaIds = [...new Set(itemsStore.selection.map(Number).filter((id) => Number.isFinite(id) && id > 0))]
    if (!targetMediaIds.length) return
    if (targetMediaIds.length === 1) {
      dialogsStore.openDuplicateReview({duplicatesBy: mode, targetMediaId: targetMediaIds[0]})
      return
    }
    const mediaTypeId = Number(item.mediaTypeId || itemsStore.environment?.media_type_id)
    dialogsStore.openDuplicateReview({
      mediaTypeId: Number.isFinite(mediaTypeId) && mediaTypeId > 0 ? mediaTypeId : null,
      duplicatesBy: mode,
      targetMediaIds,
    })
  }

  const duplicateTagItem = (): void => {
    if (!isTagPageItem(item, type) || !meta) return

    const locale = settingsStore.locale as Locale
    const translateLocal = (key: string, params: Record<string, string | number> = {}) =>
      translate(key, params, locale)

    void (async () => {
      try {
        const {data} = await typedApi.duplicateTag({id: Number(item.id)})
        const created = data.tag
        setNotification({
          type: 'success',
          title: translateLocal('meta.dialogs.duplicate_tag_done'),
          text: translateLocal('meta.dialogs.duplicate_tag_done_text', {
            name: created.name || '',
          }),
        })
        void reloadTagsCatalog()
        listSync.getItemsFromDb({ids: [created.id], type: 'tag'})
        dialogsStore.editTag(created, meta)
      } catch (error) {
        console.error('Error duplicating tag:', error)
        setNotification({
          type: 'error',
          text: translateLocal('meta.dialogs.duplicate_tag_failed'),
        })
      }
    })()
  }

  const openTagMerge = (): void => {
    if (type !== 'tag' || !meta) return

    const selectedTags = itemsStore.selection
      .map((id) => {
        const fromPage = itemsStore.getItemById(id)
        if (fromPage && isTagPageItem(fromPage, 'tag')) return fromPage
        return store.tags.find((tag) => Number(tag.id) === Number(id)) ?? null
      })
      .filter((tag): tag is Tag => Boolean(tag))

    if (selectedTags.length < 2) return

    dialogsStore.openTagMerge(selectedTags, meta)
    itemsStore.isSelect = false
  }

  const openMediaMerge = async (): Promise<void> => {
    if (type !== 'media') return
    const ids = [...itemsStore.selection]
    try {
      const selectedMedia = await resolveSelectedMediaItems(ids)
      if (selectedMedia.length !== new Set(ids).size) throw new Error('Some selected media are unavailable')
      if (selectedMedia.length < 2) return
      dialogsStore.openMediaMerge(selectedMedia)
      itemsStore.isSelect = false
    } catch (error) {
      console.error('Failed loading media for merge', error)
      setNotification({type: 'error', title: translate('media.dialogs.merge_media_failed', {}, settingsStore.locale as Locale)})
    }
  }

  const resolveTagsForMove = (): Tag[] => {
    if (type !== 'tag') return []

    if (isSelectMode()) {
      return itemsStore.selection
        .map((id) => {
          const fromPage = itemsStore.getItemById(id)
          if (fromPage && isTagPageItem(fromPage, 'tag')) return fromPage
          return store.tags.find((tag) => Number(tag.id) === Number(id)) ?? null
        })
        .filter((tag): tag is Tag => Boolean(tag))
    }

    if (isTagPageItem(item, type)) return [item]
    return []
  }

  const moveTagsToCategoryAction = (targetMetaId: number, targetName: string): void => {
    moveTagsToCategory(resolveTagsForMove(), targetMetaId, targetName)
  }

  const autoScrapeSingleScene = async (): Promise<void> => {
    if (!isMediaPageItem(item, type)) return

    await runSceneScrapeForMedia(item, { openManualOnMiss: true })
  }

  const autoScrapeSingleTag = async (): Promise<void> => {
    if (!isTagPageItem(item, type) || !meta) return

    const locale = settingsStore.locale as Locale
    const translateLocal = (key: string, params: Record<string, string | number> = {}) =>
      translate(key, params, locale)

    dialogsStore.process.show = true
    dialogsStore.process.text = translateLocal('scraper.auto_scrape_in_progress', {
      name: item.name || '',
    })

    try {
      const result = await scraperStore.autoScrapeTag({
        tag: item,
        meta,
      })

      if (result.success) {
        notificationsStore.setNotification({
          type: 'success',
          title: translateLocal('scraper.auto_scrape_done'),
          text: result.performerName || item.name || '',
        })
        listSync.getItemsFromDb({ ids: [item.id], type: 'tag' })
        void reloadTagsCatalog()
      } else {
        notifyPerformerAutoScrapeFailure({
          result,
          meta,
          t: translateLocal,
        })
      }
    } finally {
      dialogsStore.process.show = false
      dialogsStore.process.text = null
    }
  }

  const autoScrapeSingleStudio = async (): Promise<void> => {
    if (!isTagPageItem(item, type) || !meta) return

    const locale = settingsStore.locale as Locale
    const translateLocal = (key: string, params: Record<string, string | number> = {}) =>
      translate(key, params, locale)

    dialogsStore.process.show = true
    dialogsStore.process.text = translateLocal('scraper.auto_scrape_in_progress', {
      name: item.name || '',
    })

    try {
      const result = await autoScrapeStudioTag({tag: item, meta})
      if (result.success) {
        notificationsStore.setNotification({
          type: 'success',
          title: translateLocal('scraper.auto_scrape_done'),
          text: result.siteName || item.name || '',
        })
        listSync.getItemsFromDb({ids: [item.id], type: 'tag'})
        void reloadTagsCatalog()
      } else {
        notifyStudioAutoScrapeFailure({
          result,
          t: translateLocal,
        })
      }
    } finally {
      dialogsStore.process.show = false
      dialogsStore.process.text = null
    }
  }

  const autoScrapeSingleTmdbPerson = async (): Promise<void> => {
    if (!isTagPageItem(item, type) || !meta) return

    const locale = settingsStore.locale as Locale
    const translateLocal = (key: string, params: Record<string, string | number> = {}) =>
      translate(key, params, locale)

    dialogsStore.process.show = true
    dialogsStore.process.text = translateLocal('tmdb.auto_scrape_in_progress', {
      name: item.name || '',
    })

    try {
      const result = await autoScrapeTmdbPersonTag({
        tag: item,
        meta,
        dbPath: store.dbPath,
      })

      notificationsStore.setNotification({
        type: result.success
          ? (result.error === 'image_failed' ? 'warning' : 'success')
          : result.error === 'not_found' ? 'warning' : 'error',
        title: translateLocal(
          result.success
            ? (result.error === 'image_failed' ? 'tmdb.auto_scrape_image_failed' : 'tmdb.auto_scrape_done')
            : 'tmdb.auto_scrape_failed',
        ),
        text: result.personName || item.name || '',
      })

      if (result.success) {
        listSync.getItemsFromDb({ ids: [item.id], type: 'tag' })
        void reloadTagsCatalog()
      }
    } finally {
      dialogsStore.process.show = false
      dialogsStore.process.text = null
    }
  }

  const copyItemName = (): void => {
    const locale = settingsStore.locale as Locale
    void copyToClipboard(String(item.name ?? ''), {
      successText: translate('common.copied', {}, locale),
    })
  }

  const copyMediaValues = async (kind: 'title' | 'filename' | 'path'): Promise<void> => {
    const media = isSelectMode()
      ? await resolveSelectedMediaItems([...itemsStore.selection])
      : (isMediaPageItem(item, type) ? [item] : [])
    const values = media.map(entry => kind === 'title' ? String(entry.name ?? '')
      : kind === 'filename' ? path.basename((entry.path || '').replace(/\\/g, '/')) : entry.path || '')
    if (!values.some(Boolean)) return
    await copyToClipboard(values.join('\n'), {
      successText: translate('common.copied', {}, settingsStore.locale as Locale),
    })
  }

  const toggleSelect = (...args: unknown[]): void => {
    itemsStore.toggleSelect(args[0] as MouseEvent, item)
  }

  const createTagTab = (tag: {id: number, name?: unknown, metaId?: number | null}) => typedApi.createTab({
    name: String(tag.name ?? ''),
    icon: meta?.icon,
    url: '/tag',
    tagId: tag.id,
    metaId: tag.metaId || meta?.id,
    mediaTypeId: getDefaultMediaTypeId(store.mediaTypes),
  })

  const openNewTab = async (): Promise<void> => {
    if (!isTagPageItem(item, type)) return
    try {
      await createTagTab({id: item.id, name: item.name, metaId: meta?.id})
      void reloadTabsCatalog()
    } catch (e) {
      console.error(e)
      void notifyRequestError(e)
    }
  }

  const openSelectedInNewTabs = async (): Promise<void> => {
    if (type !== 'tag') return
    const tags = resolveSelectedTags([...itemsStore.selection])
    if (!tags.length) return
    // Sequential, so the tabs keep the selection order.
    for (const tag of tags) {
      try {
        await createTagTab({id: tag.id, name: tag.name, metaId: tag.metaId})
      } catch (e) {
        console.error(e)
      }
    }
    void reloadTabsCatalog()
  }

  const parseMetadata = async (): Promise<void> => {
    let videos: MediaItem[] = []
    if (isSelectMode()) {
      videos = await resolveSelectedMediaItems(itemsStore.selection)
    } else if (isMediaPageItem(item, type)) {
      videos.push(item)
    }

    const locale = settingsStore.locale as Locale
    const chunks = chunkIds(videos, 100)
    let stopped = false
    const taskId = chunks.length > 1 ? tasksStore.setTask({
      title: translate('context_menu.parse_tags_in_path', {}, locale),
      icon: 'text-box-search',
      progress: 0,
      action: () => { stopped = true },
    }) : null

    const updatedIds = new Set<number>()
    let addedCount = 0
    let failedCount = 0
    try {
      for (const [index, chunk] of chunks.entries()) {
        if (stopped) break
        let vals: ParsePathTagEntry[] = []
        try {
          const parseResponse = await typedApi.parsePathTags({
            paths: chunk.map((entry) => ({path: entry.path, mediaId: entry.id})),
          })
          vals = parseResponse.data || []
        } catch (e) {
          console.error(e)
          vals = chunk.flatMap((video) => parseFilePath(String(video.path ?? ''), video.id, {
            tags: store.tags,
            assigned: itemsStore.assigned,
          }))
        }

        const result = await linkTagsInBatches(vals, (links) => typedApi.postTagsInMedia(links))
        if (result.failed.length) console.error('Error linking parsed path tags:', result.error)
        addedCount += result.added.length
        failedCount += result.failed.length
        for (const val of vals) if (Number(val.mediaId)) updatedIds.add(Number(val.mediaId))
        if (taskId !== null) tasksStore.updateTask(taskId, {progress: (index + 1) / chunks.length * 100})
      }
    } finally {
      if (taskId !== null) tasksStore.removeTask(taskId)
    }

    const updated = [...updatedIds]
    setNotification({
      type: failedCount > 0 ? 'warning' : addedCount > 0 ? 'success' : 'info',
      title: translate('notifications_text.parsing_completed', {}, locale),
      context: videos.slice(0, 3).map(video => video.name || video.path),
      text: translate('notifications_text.tags_added_count', {count: addedCount}, locale),
      icon: 'text-box-search',
    })

    await reloadTagsCatalog()
    if (updated.length > 0) {
      listSync.getItemsFromDb({
        ids: updated,
        type: 'media',
      })
    }
  }

  // Check the selected originals, never the unrelated card used to anchor a bulk menu.
  const availableFileTargets = async (): Promise<MediaItem[]> => {
    const ids = isSelectMode() ? [...itemsStore.selection] : [item.id]
    const locale = settingsStore.locale as Locale
    let cancelled = false
    const taskId = ids.length > 1 ? tasksStore.setTask({
      title: translate('context_menu.check_files', {}, locale),
      icon: 'file-search-outline',
      progress: 0,
      action: () => { cancelled = true },
    }) : null
    try {
      const media = isSelectMode() ? await resolveSelectedMediaItems(ids)
        : (isMediaPageItem(item, type) ? [item] : [])
      const available: MediaItem[] = []
      for (const [index, entry] of media.entries()) {
        if (cancelled) return []
        if (entry.path && await checkFileExists(entry.path)) available.push(entry)
        if (taskId !== null) tasksStore.updateTask(taskId, {progress: (index + 1) / ids.length * 100})
      }
      if (cancelled) return []
      if (available.length < ids.length) {
        await setNotification({
          type: 'warning',
          context: media.filter(entry => !available.includes(entry)).slice(0, 3).map(entry => entry.name || entry.path),
          text: translate('context_menu.available_files', {available: available.length, total: ids.length}, locale),
        })
      }
      return available
    } finally {
      if (taskId !== null) tasksStore.updateTask(taskId, {done: true, action: undefined})
    }
  }

  const openVideoConversion = async (): Promise<void> => {
    const valid = await availableFileTargets()
    if (!valid.length) return
    dialogsStore.openVideoConversion(valid)
  }

  const openVideoUpscale = async (): Promise<void> => {
    const valid = (await availableFileTargets()).filter((entry) => Number(entry.id) > 0)
    if (!valid.length) return
    dialogsStore.openVideoUpscale(valid)
  }

  const updateFileInfo = async (): Promise<void> => {
    let ids: number[] = []
    if (isSelectMode()) {
      ids = itemsStore.selection
    } else {
      ids = [item.id]
    }

    const updated = await refreshMediaFileInfoMany(ids, undefined, {force: true})

    const locale = settingsStore.locale as Locale
    await setNotification({
      type: updated.length > 0 ? 'success' : 'info',
      title: translate('notifications_text.update_complete', {}, locale),
      context: ids.slice(0, 3).map(id => itemsStore.getItemById(id)?.name || (id === item.id ? item.name : null) || `#${id}`),
      text: translate('notifications_text.media_updated_count', {count: updated.length}, locale),
      icon: 'file-sync-outline',
    })

    if (updated.length > 0) {
      listSync.getItemsFromDb({
        ids: updated,
        type: 'media',
      })
    }
  }

  const openMoreLikeThis = async (): Promise<void> => {
    if (!isMediaPageItem(item, type)) return
    const seedId = Number(item.id)
    if (!Number.isFinite(seedId) || seedId <= 0) return

    const locale = settingsStore.locale as Locale
    const tr = (key: string, params: Record<string, string | number> = {}) =>
      translate(key, params, locale)

    let ids: number[] = []
    try {
      // Same hybrid ranking as Home Similar (CLIP + tags, series diversity).
      let data: {
        hasSignals?: boolean
        ids?: number[]
      } | null = null
      try {
        const response = await typedApi.similarHybrid({seedId, limit: 48})
        data = response.data
      } catch (hybridError) {
        // Dev HMR / older bundles may miss similarHybrid — fall back to CLIP.
        console.warn('similarHybrid failed, falling back to similarByClip', hybridError)
        const response = await typedApi.similarByClip({seedId, limit: 48})
        const clip = response.data
        data = {
          hasSignals: Boolean(clip?.hasEmbedding && Array.isArray(clip.ids) && clip.ids.length > 1),
          ids: clip?.ids,
        }
      }

      if (!data?.hasSignals) {
        setNotification({
          type: 'info',
          title: tr('context_menu.more_like_this_none'),
          icon: 'image-search-outline',
        })
        return
      }
      ids = Array.isArray(data.ids)
        ? data.ids.map(Number).filter((id) => Number.isFinite(id) && id > 0)
        : []
      if (ids.length <= 1) {
        setNotification({
          type: 'info',
          title: tr('context_menu.more_like_this_none'),
          icon: 'image-search-outline',
        })
        return
      }
    } catch (error) {
      console.error('Failed to find similar media:', error)
      setNotification({
        type: 'error',
        title: tr('context_menu.more_like_this_failed'),
        text: error instanceof Error ? error.message : String(error || ''),
        icon: 'image-search-outline',
      })
      return
    }

    try {
      const seedName = String(item.name || item.basename || '').trim()
      await openMediaList({
        mediaTypeId: item.mediaTypeId || currentMediaType.value?.id,
        ids,
        scope: {
          kind: 'similar',
          label: seedName
            ? tr('home.widgets.similar_to', {name: seedName})
            : tr('filters.similar_scope'),
        },
      })
    } catch (error) {
      console.error('Failed to open similar media list:', error)
      setNotification({
        type: 'error',
        title: tr('context_menu.more_like_this_failed'),
        text: error instanceof Error ? error.message : String(error || ''),
        icon: 'image-search-outline',
      })
    }
  }

  const applyTagsFromSimilar = async (): Promise<void> => {
    const locale = settingsStore.locale as Locale
    const tr = (key: string, params: Record<string, string | number> = {}) =>
      translate(key, params, locale)

    let ids = [Number(item.id)].filter((id) => Number.isFinite(id) && id > 0)
    if (isSelectMode()) {
      ids = itemsStore.selection.map(Number).filter((id) => Number.isFinite(id) && id > 0)
    }
    if (!ids.length || !isMediaPageItem(item, type)) return

    try {
      const {applied, suggested} = await suggestTagsForMany(ids, {
        apply: true,
        tagLimit: 12,
        neighborLimit: 24,
      }, {
        title: tr('context_menu.apply_tags_from_similar'),
        icon: 'tag-plus-outline',
      })
      if (!applied && !suggested) {
        setNotification({
          type: 'info',
          title: tr('context_menu.apply_tags_from_similar'),
          context: ids.slice(0, 3).map(id => itemsStore.getItemById(id)?.name || (id === item.id ? item.name : null) || `#${id}`),
          text: tr('context_menu.apply_tags_from_similar_empty'),
          icon: 'tag-plus-outline',
        })
        return
      }
      listSync.getItemsFromDb({ids, type: 'media'})
      setNotification({
        type: applied > 0 ? 'success' : 'info',
        title: tr('context_menu.apply_tags_from_similar'),
        context: ids.slice(0, 3).map(id => itemsStore.getItemById(id)?.name || (id === item.id ? item.name : null) || `#${id}`),
        text: tr('context_menu.apply_tags_from_similar_done', {applied, suggested}),
        icon: 'tag-plus-outline',
      })
    } catch (error) {
      console.error('Failed to apply tags from similar media:', error)
      setNotification({
        type: 'error',
        title: tr('context_menu.apply_tags_from_similar'),
        context: ids.slice(0, 3).map(id => itemsStore.getItemById(id)?.name || (id === item.id ? item.name : null) || `#${id}`),
        text: tr('context_menu.apply_tags_from_similar_failed'),
        icon: 'tag-plus-outline',
      })
    }
  }

  const openSemanticallySimilar = async (): Promise<void> => {
    if (!isMediaPageItem(item, type)) return
    const seedId = Number(item.id)
    if (!Number.isFinite(seedId) || seedId <= 0) return

    dialogsStore.openSimilarWall({
      seedId,
      mediaTypeId: item.mediaTypeId || currentMediaType.value?.id || null,
    })
  }

  const playSimilarRadio = async (): Promise<void> => {
    if (!isMediaPageItem(item, type)) return
    const {startSimilarRadio} = await import('@/services/similarRadio')
    await startSimilarRadio(item)
  }

  const detectFacesForSelection = async (): Promise<void> => {
    let ids = [Number(item.id)]
    if (isSelectMode()) ids = itemsStore.selection.map(Number).filter((id) => Number.isFinite(id))
    if (!ids.length) return

    await runFaceDetectionForMediaIds({
      mediaIds: ids,
      locale: settingsStore.locale as Locale,
      contextItem: isMediaPageItem(item, type) ? item : null,
      reloadMediaItems: (mediaIds) => {
        listSync.getItemsFromDb({
          ids: mediaIds,
          type: 'media',
        })
      },
    })
  }

  const generateChaptersForSelection = async (): Promise<void> => {
    let ids = [Number(item.id)]
    if (isSelectMode()) ids = itemsStore.selection.map(Number).filter((id) => Number.isFinite(id))
    if (!ids.length) return

    const locale = settingsStore.locale as Locale
    const tr = (key: string, params: Record<string, string | number> = {}) => translate(key, params, locale)
    // A single video is quick; only batches take the auto-chapters slot.
    const heavyToken = ids.length > 1 ? await tasksStore.acquireHeavyTask('autoChapters') : null
    if (ids.length > 1 && !heavyToken) return
    const controller = new AbortController()
    const taskId = tasksStore.setTask({
      title: tr('context_menu.generate_chapters'),
      subtitle: tr('context_menu.generate_chapters_progress', {
        processed: 0,
        total: ids.length,
        percent: 0,
      }),
      icon: 'bookmark-multiple-outline',
      progress: 0,
      action: () => controller.abort(),
    })

    try {
      let created = 0
      let skipped = 0
      let failed = 0
      await typedApi.streamAutoChapterGeneration(
        {
          mediaIds: ids,
          force: true,
          useSilence: true,
          locale: String(locale || 'en'),
        },
        {signal: controller.signal},
        (event) => {
          if (event.type === 'progress' || event.type === 'item') {
            created = Number(event.created) || created
            skipped = Number(event.skipped) || skipped
            failed = Number(event.failed) || failed
            const processed = Number(event.processed) || 0
            const total = Number(event.total) || ids.length
            const itemProgress = Math.min(1, Math.max(0, Number(event.itemProgress) || 0))
            const effective = processed + (event.type === 'progress' ? itemProgress : 0)
            const percent = total > 0 ? Math.min((effective / total) * 100, 100) : 0
            tasksStore.updateTask(taskId, {
              subtitle: tr('context_menu.generate_chapters_progress', {
                processed,
                total,
                percent: Math.round(percent),
              }),
              progress: percent,
            })
          }
          if (event.type === 'error') {
            throw new Error(event.message || tr('common.error'))
          }
        },
      )
      tasksStore.updateTask(taskId, {
        subtitle: tr('context_menu.generate_chapters_done', {created, skipped, failed}),
        progress: 100,
        color: 'success',
        done: true,
        action: undefined,
      })
      setNotification({
        type: created > 0 ? 'success' : 'info',
        title: tr('context_menu.generate_chapters'),
        text: tr('context_menu.generate_chapters_done', {created, skipped, failed}),
        icon: 'bookmark-multiple-outline',
      })
    } catch (error) {
      if ((error as Error)?.name === 'AbortError') {
        tasksStore.updateTask(taskId, {
          subtitle: tr('common.stop'),
          color: 'warning',
          done: true,
          action: undefined,
        })
        return
      }
      const message = error instanceof Error ? error.message : String(error)
      tasksStore.updateTask(taskId, {
        subtitle: message,
        color: 'error',
        done: true,
        action: undefined,
      })
      setNotification({
        type: 'error',
        title: tr('context_menu.generate_chapters'),
        text: message,
      })
    } finally {
      tasksStore.releaseHeavyTask(heavyToken)
    }
  }

  const moveTo = async (): Promise<void> => {
    const media = await availableFileTargets()
    const ids = media.map(entry => entry.id)
    if (!ids.length) return

    const cb = (movedIds: number[]): void => {
      listSync.getItemsFromDb({
        ids: movedIds,
        type: 'media',
      })
    }

    operationsStore.moving.ids = ids
    operationsStore.moving.items = null
    // path-browserify uses POSIX separators, including when the server runs on Windows.
    const sourcePath = media[0].path || ''
    let folder = path.dirname(sourcePath.replace(/\\/g, '/'))
    // Preserve the drive root: C: is relative to the drive's working directory.
    if (/^[a-z]:$/i.test(folder)) folder += '/'
    operationsStore.moving.folderPath = sourcePath.includes('\\') ? folder.replace(/\//g, '\\') : folder
    operationsStore.moving.callback = cb
    operationsStore.moving.dialog = true
  }

  const organizeFolderByTag = async (): Promise<void> => {
    const media = await availableFileTargets()
    const ids = media.map(entry => entry.id)
    if (!ids.length) return
    operationsStore.create_folder_move_media.ids = ids
    operationsStore.create_folder_move_media.dialog = true
  }

  const addMediaToPlaylist = async (mediaId: number, playlistId: number): Promise<void> => {
    const locale = settingsStore.locale as Locale
    const ids = isSelectMode() ? [...itemsStore.selection] : [mediaId]
    const result = await addToPlaylist(playlistId, ids)
    notifyPlaylistAdd(result, {
      title: translate('playlists.add_to_playlist', {}, locale),
      name: String(store.playlists?.find((playlist: Playlist) => playlist.id === playlistId)?.name ?? ''),
      t: (key, params) => translate(key, params, locale),
    })
    // Keep the selection when something was not added, so the user can try again.
    if (!result.failedIds.length) itemsStore.isSelect = false
    listSync.getItemsFromDb({ids, type: 'media'})
  }

  const resolveSelectedMedia = resolveSelectedMediaItems

  const deleteItem = (): void => {
    const locale = settingsStore.locale as Locale
    const selectedIds = isSelectMode() ? [...itemsStore.selection] : [item.id]
    const bulkSelection = isSelectMode()
    const itemsById = new Map<number, MediaItem | Tag>()
    if (type === 'tag') {
      for (const tag of store.tags) itemsById.set(tag.id, tag)
    }
    for (const entry of itemsStore.entities) itemsById.set(entry.id, entry)
    itemsById.set(Number(item.id), item as MediaItem | Tag)
    const resolveItemById = (id: number) => itemsById.get(id) ?? null

    const previewCandidates: Array<MediaItem | Tag> = []
    if (isSelectMode()) {
      for (const id of itemsStore.selection) {
        const found = resolveItemById(id)
        if (found) previewCandidates.push(found)
      }
    } else {
      previewCandidates.push(item)
    }

    const zipArchiveNames = [...new Set(
      previewCandidates
        .map((entry) => {
          if (!isMediaPageItem(entry, type)) return null
          const zipPath = getZipArchivePath(mediaPageItemPath(entry, type))
          return zipPath ? zipArchiveBasename(zipPath) : null
        })
        .filter((name): name is string => Boolean(name)),
    )]
    const hasZipGallery = zipArchiveNames.length > 0

    /**
     * Select-all style deletes can cover 100k+ items, so a selection goes to one server job:
     * progress can be stopped, and only confirmed ids leave the list.
     */
    const runSelectionDelete = async ({
      withFile,
      permanent,
    }: {
      withFile: boolean
      permanent: boolean
    }): Promise<void> => {
      const ids = [...selectedIds]
      const namesById = new Map(previewCandidates.map(entry => [entry.id, entry.name]))

      // Clear selection up front so the same ids cannot be submitted twice while this runs.
      itemsStore.selection = []
      itemsStore.selected_last = null
      itemsStore.isSelect = false

      await runBulkDeleteJob({
        ids,
        permanent,
        describe: selected => selected.slice(0, 3).map(id => namesById.get(id) || `#${id}`),
        start: () => type === 'tag'
          ? typedApi.startEntityDeleteJob('Tag', {ids, permanent})
          : typedApi.startMediaDeleteJob({ids, with_file: withFile, permanent}),
        onSettled: async ({doneIds, failedIds, remainingIds}) => {
          if (doneIds.length) listSync.removeEntitiesFromState({ids: doneIds, type})
          itemsStore.selection = [...failedIds, ...remainingIds]
          itemsStore.selectionAnchor = null
          itemsStore.isSelect = itemsStore.selection.length > 0
          if (type === 'tag') await reloadTagsCatalog()
          else eventBus.emit('update:watcher')
        },
      })
    }

    const runDelete = async ({
      withFile,
      permanent,
      deleteZipGallery,
      deleteZipFile,
    }: {
      withFile: boolean
      permanent: boolean
      deleteZipGallery: boolean
      deleteZipFile: boolean
    }): Promise<void> => {
      const ids = selectedIds

      if (bulkSelection && (type === 'tag' || (type === 'media' && !deleteZipGallery))) {
        await runSelectionDelete({withFile, permanent})
        return
      }

      const deleted_items_names: string[] = []
      const deletedIds = new Set<number>()
      const handledZipArchives = new Set<string>()
      let softDeleted = !permanent && (type === 'media' || type === 'tag')
      const itemsToDelete = type === 'media' && bulkSelection
        ? await resolveSelectedMedia(ids)
        : ids
          .map((id) => resolveItemById(id))
          .filter((entry): entry is MediaItem | Tag => Boolean(entry))

      for (const found of itemsToDelete) {
        const itemData: DeleteItemPayload = {
          with_file: withFile,
          permanent,
          id: found.id,
        }

        if (isTagPageItem(found, type)) {
          itemData.metaId = Number(found.metaId ?? meta?.id)
        } else if (isMediaPageItem(found, type)) {
          itemData.metaId = meta?.id
          itemData.path = found.path
          const mediaType = getCurrentMediaType(store.mediaTypes, found.mediaTypeId)
          itemData.type = getMediaDeleteAssetFolder(mediaType) ?? undefined

          const zipPath = getZipArchivePath(found.path)
          if (deleteZipGallery && zipPath) {
            if (handledZipArchives.has(zipPath)) continue
            itemData.delete_zip_gallery = true
            itemData.delete_zip_file = deleteZipFile
            itemData.with_file = false
            itemData.permanent = true
          }
        }

        try {
          const response = await typedApi.deleteEntityOne(type, itemData)
          deleted_items_names.push(String(found.name ?? ''))
          if (deleteZipGallery && isMediaPageItem(found, type)) {
            const zipPath = getZipArchivePath(found.path)
            if (zipPath) handledZipArchives.add(zipPath)
          }
          const responseData = response.data as {deletedIds?: number[]; softDeleted?: boolean} | undefined
          if (responseData?.softDeleted === false || permanent || deleteZipGallery) softDeleted = false
          if (type !== 'media' && type !== 'tag') softDeleted = false
          const responseIds = Array.isArray(responseData?.deletedIds)
            ? responseData.deletedIds
            : [found.id]
          for (const deletedId of responseIds) {
            deletedIds.add(Number(deletedId))
          }
        } catch (e) {
          console.error(e)
        }
      }

      const removedIds = [...deletedIds]
      const remainingIds = ids.filter(id => !deletedIds.has(id))

      itemsStore.selection = remainingIds
      itemsStore.selected_last = null
      itemsStore.selectionAnchor = null
      itemsStore.isSelect = remainingIds.length > 0

      {
        const locale = settingsStore.locale as Locale
        notificationsStore.setNotification({
          type: remainingIds.length ? 'warning' : 'info',
          title: remainingIds.length
            ? translate('notifications_text.items_delete_failed', {}, locale)
            : softDeleted
              ? translate('notifications_text.items_moved_to_trash', {}, locale)
              : translate('notifications_text.items_deleted', {}, locale),
          text: remainingIds.length
            ? translate('notifications_text.items_delete_failed_count', {count: remainingIds.length}, locale)
            : notificationContext(deleted_items_names),
        })
      }


      listSync.removeEntitiesFromState({
        ids: removedIds,
        type,
      })

      if (type === 'tag') {
        await reloadTagsCatalog()
      }

      if (type === 'media') {
        eventBus.emit('update:watcher')
      }
    }

    const archives = zipArchiveNames.join(', ')
    const previewNames = previewCandidates
      .map((entry) => String(entry.name ?? '').trim())
      .filter(Boolean)
    const previewCount = bulkSelection ? selectedIds.length : previewNames.length
    const previewLabel = previewNames.length
      ? `${previewNames.slice(0, 5).join(', ')}${previewCount > Math.min(previewNames.length, 5) ? '…' : ''}${previewCount > 1 ? ` (${previewCount})` : ''}`
      : bulkSelection ? String(previewCount) : ''

    dialogsStore.confirm.permanentText = ''
    dialogsStore.confirm.warnOriginalDeletion = false
    dialogsStore.confirm.confirmText = previewCount > 1 && !hasZipGallery
      ? translate('common.delete_count', {count: previewCount}, locale)
      : ''
    if (hasZipGallery) {
      dialogsStore.confirm.text = translate(
        'media.delete_zip_confirm',
        { archives },
        locale,
      )
      dialogsStore.confirm.checkBoxText = translate('actions.delete_zip_gallery', {}, locale)
      dialogsStore.confirm.checkBox2Text = translate('actions.delete_zip_file', {}, locale)
      dialogsStore.confirm.checkBox2RequiresPrimary = true
    } else if (type === 'media' || type === 'tag') {
      const base = translate('media.move_to_trash_confirm', {}, locale)
      dialogsStore.confirm.text = previewLabel ? `${base}\n${previewLabel}` : base
      const permanentBase = translate('media.delete_permanently_confirm', {}, locale)
      dialogsStore.confirm.permanentText = previewLabel ? `${permanentBase}\n${previewLabel}` : permanentBase
      dialogsStore.confirm.warnOriginalDeletion = type === 'media'
      dialogsStore.confirm.checkBoxText = translate('actions.delete_permanently', {}, locale)
      dialogsStore.confirm.checkBox2Text = type === 'media'
        ? translate('actions.also_delete_files', {}, locale)
        : ''
      dialogsStore.confirm.checkBox2RequiresPrimary = type === 'media'
    } else {
      const base = translate('media.delete_from_app_confirm', {}, locale)
      dialogsStore.confirm.text = previewLabel ? `${base}\n${previewLabel}` : base
      dialogsStore.confirm.checkBoxText = ''
      dialogsStore.confirm.checkBox2Text = ''
    }

    dialogsStore.confirm.notice = ''
    dialogsStore.confirm.noticeActionText = ''
    dialogsStore.confirm.noticeAction = null
    if (type === 'media' && !hasZipGallery && selectedIds.length > 0) {
      // Show the real consequences (also for pages not loaded) before the user confirms.
      const showImpact = bulkSelection && selectedIds.length > 1
      const scope = itemsStore.filterSelectionScope
      const wholeFilter = bulkSelection && scope && scope.revision === itemsStore.selectionRevision && scope.count === selectedIds.length
        ? scope.filter
        : null
      const baseText = dialogsStore.confirm.text
      const request = wholeFilter
        ? typedApi.getMediaFilterSelectionStats(wholeFilter).then(response => response.data)
        : (async () => {
          const total = {count: 0, filesize: 0, missing: 0, unknownSize: 0, multiCopyCards: 0, multiCopyRemotePrefixes: [] as string[]}
          const prefixes = new Set<string>()
          for (let offset = 0; offset < selectedIds.length; offset += 5000) {
            const {data} = await typedApi.getMediaSelectionStats(selectedIds.slice(offset, offset + 5000))
            total.count += data.count
            total.filesize += data.filesize
            total.missing += data.missing
            total.unknownSize += data.unknownSize
            total.multiCopyCards += data.multiCopyCards || 0
            for (const prefix of data.multiCopyRemotePrefixes || []) prefixes.add(prefix)
          }
          total.multiCopyRemotePrefixes = [...prefixes].sort()
          return total
        })()
      void request.then(data => {
        if (!dialogsStore.confirm.show || dialogsStore.confirm.text !== baseText) return
        if (showImpact) {
          const impact = translate('media.delete_impact', {
            count: data.count,
            size: getReadableFileSize(data.filesize),
            missing: data.missing,
          }, locale)
          dialogsStore.confirm.text = `${baseText}\n${impact}`
          dialogsStore.confirm.permanentText += `\n${impact}`
        }
        const multiCopyCards = Number(data.multiCopyCards) || 0
        if (multiCopyCards > 0) {
          // Trash removes the whole card with every copy; offer detaching one source's copies instead.
          const prefixes = data.multiCopyRemotePrefixes || []
          dialogsStore.confirm.notice = translate('media.delete_copies_notice', {count: multiCopyCards}, locale)
          dialogsStore.confirm.noticeActionText = translate('media.delete_copies_detach', {}, locale)
          dialogsStore.confirm.noticeAction = () => {
            dialogsStore.detachCopies.prefix = prefixes.length === 1 ? prefixes[0] : ''
            dialogsStore.detachCopies.mediaIds = [...selectedIds]
            dialogsStore.detachCopies.allExceptPrimary = false
            dialogsStore.detachCopies.show = true
          }
        }
      }).catch(error => console.warn('Failed loading delete impact', error))
    }

    dialogsStore.confirm.action = () => {
      const deleteZipGallery = hasZipGallery && dialogsStore.confirm.checkBox
      const deleteZipFile = deleteZipGallery && dialogsStore.confirm.checkBox2
      const permanent = hasZipGallery
        ? deleteZipGallery
        : Boolean(dialogsStore.confirm.checkBox)
      const withFile = hasZipGallery
        ? false
        : type === 'media' && Boolean(dialogsStore.confirm.checkBox2)

      return runDelete({
        withFile,
        permanent,
        deleteZipGallery,
        deleteZipFile,
      }).catch(error => {
        console.error('Failed deleting selection', error)
        setNotification({type: 'error', title: translate('notifications_text.items_delete_failed', {}, locale)})
      })
    }
    dialogsStore.confirm.show = true
  }

  const play = (forceSystem = false): void => {
    if (!isMediaPageItem(item, type)) return
    itemsStore.playVideo({
      video: item,
      player: forceSystem ? 'system' : 'default',
    })
  }

  const openInExternalPlayer = async (player: 'mpv' | 'iina'): Promise<void> => {
    if (!isMediaPageItem(item, type)) return
    const mediaPath = mediaPageItemPath(item, type)
    if (!mediaPath) return

    const locale = settingsStore.locale as Locale
    const playerLabel = translate(
      player === 'iina' ? 'context_menu.iina' : 'context_menu.mpv',
      {},
      locale,
    )

    try {
      setExternalPlayingMedia(item.id, item.duration)
      try {
        await typedApi.openInExternalPlayer({
          path: mediaPath,
          player,
          mediaId: Number(item.id) || undefined,
        })
      } catch (error) {
        clearExternalPlayingMedia(Number(item.id))
        throw error
      }
      await itemsStore.countViewNumber(item, 'media')
    } catch (error) {
      const err = error as {response?: {data?: {message?: string}}; message?: string}
      setNotification({
        type: 'error',
        title: playerLabel,
        text: err.response?.data?.message || err.message || String(error),
        filePath: mediaPath,
      })
    }
  }

  return {
    getContextMenu,
    editItem,
    toggleSelect,
    openNewTab,
    parseMetadata,
    updateFileInfo,
    moveTo,
    organizeFolderByTag,
    addMediaToPlaylist,
    deleteItem,
    play,
  }
}
