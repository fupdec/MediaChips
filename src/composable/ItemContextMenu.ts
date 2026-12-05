import {computed} from 'vue'
import {getReadableFileSize} from '@/services/formatUtils'
import {typedApi} from '@/services/typedApi'
import type {BulkJobSnapshot} from '@/services/typedApi/media'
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
import path from 'path-browserify'
import {
  getCurrentMediaType,
  getDefaultMediaTypeId,
  getMediaDeleteAssetFolder,
  isAudioMediaType,
  isImageMediaType,
  isVideoMediaType,
} from '@/utils/mediaType'
import {resolveOpenMediaKind} from '@/utils/openMediaKind'
import {openTextMedia} from '@/utils/openTextMedia'
import {isInAppTextPreviewPath} from '@/utils/textPreview'
import {setNotification} from '@/services/notificationService'
import {refreshMediaFileInfoMany} from '@/services/mediaFileInfoService'
import {runFaceDetectionForMediaIds} from '@/composable/useFaceDetectionTask'
import {openPath} from '@/services/shellService'
import {detectAppPlatform} from '@/composable/useAppPlatform'
import {copyToClipboard} from '@/utils/copyToClipboard'
import {parseFilePath} from '@/services/pathTagParser'
import translate, {type Locale} from '@/utils/translate'
import {resolveSelectedTags} from '@/utils/resolveSelectedTags'
import {resolveSelectedMediaItems} from '@/utils/resolveSelection'
import {useScraperStore} from '@mediachips/plugin-adult/stores/scraper'
import {useAutoScrapeBatch} from '@mediachips/plugin-adult/composables/useAutoScrapeBatch'
import {useAutoSceneScrapeBatch} from '@mediachips/plugin-adult/composables/useAutoSceneScrapeBatch'
import {useSceneScraperStore} from '@mediachips/plugin-adult/stores/sceneScraper'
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
import type { MediaItem, Meta, Playlist, Tag } from '@/types/stores'
import {
  getZipArchivePath,
  zipArchiveBasename,
} from '@shared/zipPath'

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
  const tmdbPersonBatch = useTmdbPersonAutoScrapeBatch()

  const isSelectMode = () => !options.singleItem && itemsStore.isSelect

  const currentMediaType = computed(() => {
    if (isMediaPageItem(item, type)) {
      return getCurrentMediaType(store.mediaTypes, item.mediaTypeId || itemsStore.environment?.media_type_id)
    }
    return getCurrentMediaType(store.mediaTypes, itemsStore.environment?.media_type_id)
  })

  const getContextMenu = (): ItemContextMenuEntry[] => {
    const locale = settingsStore.locale as Locale
    const t = (key: string, params: Record<string, string | number> = {}) => translate(key, params, locale)
    const contextMenu: ItemContextMenuEntry[] = []
    const canAutoScrape = type === 'tag'
      && isAdultUiAvailable()
      && Boolean(meta?.scraper)
    const canTmdbPersonAutoScrape = type === 'tag'
      && isTmdbUiAvailable()
      && isTmdbPersonCategory(meta, itemsStore.sortedAssigned)
    const canSceneAutoScrape = type === 'media'
      && isAdultUiAvailable()
      && isVideoMediaType(currentMediaType.value)

    if (!isSelectMode()) {
      contextMenu.push({
        name: t('common.edit'),
        type: 'item',
        icon: 'pencil',
        action: editItem,
      })

      if (type === 'media' && sessionFocusStore.isActive) {
        contextMenu.push({
          name: sessionFocusStore.tags.length === 1
            ? t('session_focus.apply_menu', {name: sessionFocusStore.tag?.name || ''})
            : t('session_focus.apply_all_menu', {count: sessionFocusStore.tags.length}),
          type: 'item',
          icon: 'bullseye-arrow',
          action: () => {
            void applyFocusTagToMediaIds([item.id])
          },
        })
      }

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

      if (type === 'media' && sessionFocusStore.isActive) {
        contextMenu.push({
          name: sessionFocusStore.tags.length === 1
            ? t('session_focus.apply_menu', {name: sessionFocusStore.tag?.name || ''})
            : t('session_focus.apply_all_menu', {count: sessionFocusStore.tags.length}),
          type: 'item',
          icon: 'bullseye-arrow',
          disabled: itemsStore.selection.length === 0,
          action: () => {
            void applyFocusTagToMediaIds([...itemsStore.selection])
          },
        })
      }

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

      if (type === 'media') {
        contextMenu.push({
          name: t('context_menu.merge_media'),
          type: 'item',
          icon: 'set-merge',
          disabled: itemsStore.selection.length < 2,
          action: openMediaMerge,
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

      if (canSceneAutoScrape) {
        contextMenu.push({
          name: t('context_menu.bulk_auto_scrape_scenes'),
          type: 'item',
          icon: 'cloud-download',
          disabled: itemsStore.selection.length === 0 || sceneScraperStore.autoScrapeInProgress || heavyBusy('sceneScraperBatch'),
          action: () => {
            void runSceneScrapeForSelection()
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
    } else if (type === 'media') {
      // File tools + find-similar submenus (single-item and multi-select).
      const selectionEmpty = isSelectMode() && itemsStore.selection.length === 0
      const toolsMenu: ItemContextMenuEntry[] = []
      const similarMenu: ItemContextMenuEntry[] = []

      const openCardAction = (kind: 'copies' | 'originals' | 'relink' | 'history' | 'metadata') => {
        if (!isMediaPageItem(item, type)) return
        const mediaIds = isSelectMode() ? [...itemsStore.selection] : [item.id]
        if (!mediaIds.length) return
        dialogsStore.mediaCardAction = {kind, mediaIds, media: item}
      }
      const cardActions = [
        {kind: 'copies', key: 'copies.title', icon: 'file-multiple-outline', single: true},
        {kind: 'originals', key: 'originals.title', icon: 'file-cog-outline'},
        {kind: 'relink', key: 'media.relink.locate', icon: 'file-link-outline', single: true},
        {kind: 'history', key: 'change_history.title', icon: 'history', single: true},
        {kind: 'metadata', key: 'metadata_transfer.title', icon: 'database-export-outline'},
      ] as const
      const fileMenu: ItemContextMenuEntry[] = []
      for (const entry of cardActions) {
        if ('single' in entry && entry.single && isSelectMode()) continue
        fileMenu.push({
          name: t(entry.key),
          type: 'item',
          icon: entry.icon,
          disabled: selectionEmpty,
          action: () => openCardAction(entry.kind),
        })
      }
      // Order: Edit, Tools, Manage file, divider, Find similar/duplicates, divider.
      // Appended once all submenus are built (see below).
      const manageFileEntry: ItemContextMenuEntry = {
        name: t('context_menu.manage_file'),
        type: 'menu',
        icon: 'file-cog-outline',
        disabled: selectionEmpty,
        menu: fileMenu,
      }

      toolsMenu.push({
        name: t('context_menu.parse_tags_in_path'),
        type: 'item',
        icon: 'text-box-search',
        disabled: selectionEmpty,
        action: parseMetadata,
      })

      if (isVideoMediaType(currentMediaType.value)) {
        toolsMenu.push({
          name: t('context_menu.detect_faces'),
          type: 'item',
          icon: 'face-recognition',
          disabled: !is_file_exists || selectionEmpty || batchHeavyBusy('faceDetection'),
          action: detectFacesForSelection,
        })
        toolsMenu.push({
          name: t('context_menu.convert_video'),
          type: 'item',
          icon: 'sync',
          disabled: !is_file_exists || selectionEmpty,
          action: openVideoConversion,
        })
        toolsMenu.push({
          name: t('context_menu.generate_chapters'),
          type: 'item',
          icon: 'bookmark-multiple-outline',
          disabled: !is_file_exists || selectionEmpty || batchHeavyBusy('autoChapters'),
          action: generateChaptersForSelection,
        })

        if (isMediaPageItem(item, type)) {
          toolsMenu.push({
            name: t('context_menu.apply_tags_from_similar'),
            type: 'item',
            icon: 'tag-plus-outline',
            disabled: selectionEmpty,
            action: applyTagsFromSimilar,
          })
          similarMenu.push({
            name: t('context_menu.more_like_this'),
            type: 'item',
            icon: 'image-search-outline',
            // Seed is the right-clicked item (also available while multi-selecting).
            action: openMoreLikeThis,
          })
          similarMenu.push({
            name: t('context_menu.semantically_similar'),
            type: 'item',
            icon: 'brain',
            action: openSemanticallySimilar,
          })
          similarMenu.push({
            name: t('context_menu.play_similar_radio'),
            type: 'item',
            icon: 'radio-tower',
            disabled: !is_file_exists,
            action: playSimilarRadio,
          })
        }
      }

      if (
        isImageMediaType(currentMediaType.value)
        && isMediaPageItem(item, type)
      ) {
        similarMenu.push({
          name: t('context_menu.semantically_similar'),
          type: 'item',
          icon: 'brain',
          action: openSemanticallySimilar,
        })
      }

      // One entry using the shared similarity policy (exact copies, pending, other versions).
      // Legacy per-field modes (path / size / fingerprint / visual hash) stay in the app bar and Settings.
      // While multi-selecting two or more cards, the whole selection is checked; otherwise the seed is the right-clicked item.
      const bulkDuplicates = isSelectMode() && itemsStore.selection.length > 1
      const duplicatesEntry: ItemContextMenuEntry | null = isMediaPageItem(item, type)
        ? {
          name: t('context_menu.find_duplicates'),
          type: 'item' as const,
          icon: 'content-duplicate',
          action: () => bulkDuplicates ? findDuplicatesOfSelection('similarity') : findDuplicatesOfItem('similarity'),
        }
        : null

      const similarGroup: ItemContextMenuEntry[] = []
      if (similarMenu.length) {
        similarGroup.push({
          name: t('context_menu.find_similar'),
          type: 'menu',
          icon: 'compare',
          menu: similarMenu,
        })
      }
      if (duplicatesEntry) similarGroup.push(duplicatesEntry)
      if (toolsMenu.length) {
        contextMenu.push({
          name: t('context_menu.tools'),
          type: 'menu',
          icon: 'wrench',
          menu: toolsMenu,
        })
      }
      contextMenu.push(manageFileEntry)
      if (similarGroup.length) {
        contextMenu.push({type: 'divider'}, ...similarGroup)
      }
      contextMenu.push({type: 'divider'})

      if (canSceneAutoScrape && isMediaPageItem(item, type) && !isSelectMode()) {
        contextMenu.push({
          name: t('context_menu.auto_scrape_scene'),
          type: 'item',
          icon: 'cloud-download',
          disabled: sceneScraperStore.autoScrapeInProgress,
          action: () => {
            void autoScrapeSingleScene()
          },
        })
      }

      contextMenu.push({
        name: t('context_menu.update_file_info'),
        type: 'item',
        icon: 'file-sync-outline',
        disabled: !is_file_exists || selectionEmpty,
        action: updateFileInfo,
      })

      // Playback + playlist
      const isPlaylistMedia = isVideoMediaType(currentMediaType.value)
        || isAudioMediaType(currentMediaType.value)

      if (!isSelectMode()) {
        contextMenu.push({type: 'divider'})

        if (isVideoMediaType(currentMediaType.value)) {
          const playInMenu: ItemContextMenuEntry[] = [
            {
              name: t('context_menu.mediachips_player'),
              type: 'item',
              icon: 'open-in-app',
              disabled: !is_file_exists,
              action: () => {
                play()
              },
            },
            {
              name: t('context_menu.external_player'),
              type: 'item',
              icon: 'open-in-new',
              disabled: !is_file_exists,
              action: () => {
                play(true)
              },
            },
            {
              name: t('context_menu.mpv'),
              type: 'item',
              icon: 'play-box',
              disabled: !is_file_exists,
              action: () => {
                void openInExternalPlayer('mpv')
              },
            },
          ]

          if (detectAppPlatform().isMac) {
            playInMenu.push({
              name: t('context_menu.iina'),
              type: 'item',
              icon: 'play-box-outline',
              disabled: !is_file_exists,
              action: () => {
                void openInExternalPlayer('iina')
              },
            })
          }

          contextMenu.push({
            name: t('context_menu.play_video_in'),
            type: 'menu',
            icon: 'play-circle',
            disabled: !is_file_exists,
            menu: playInMenu,
          })
        }

        if (isAudioMediaType(currentMediaType.value)) {
          contextMenu.push({
            name: t('context_menu.play_audio_in'),
            type: 'menu',
            icon: 'play-circle',
            disabled: !is_file_exists,
            menu: [
              {
                name: t('context_menu.mediachips_player'),
                type: 'item',
                icon: 'open-in-app',
                disabled: !is_file_exists,
                action: () => {
                  play()
                },
              },
              {
                name: t('context_menu.external_player'),
                type: 'item',
                icon: 'open-in-new',
                disabled: !is_file_exists,
                action: () => {
                  play(true)
                },
              },
            ],
          })
        }

        if (resolveOpenMediaKind(currentMediaType.value) === 'view-image') {
          contextMenu.push({
            name: t('context_menu.view_image'),
            type: 'item',
            icon: 'image-search',
            disabled: !is_file_exists,
            action: () => {
              if (isMediaPageItem(item, type)) {
                itemsStore.viewImage({image: item})
              }
            },
          })
          contextMenu.push({
            name: t('context_menu.open_image_file'),
            type: 'item',
            icon: 'file-image',
            disabled: !is_file_exists,
            action: () => {
              openPath(mediaPageItemPath(item, type))
            },
          })
        }

        {
          const textKind = resolveOpenMediaKind(currentMediaType.value, {
            path: mediaPageItemPath(item, type),
          })
          if (textKind === 'open-path' || textKind === 'preview-text') {
            const path = mediaPageItemPath(item, type)
            if (isInAppTextPreviewPath(path)) {
              contextMenu.push({
                name: t('context_menu.preview_text_file'),
                type: 'item',
                icon: 'eye',
                disabled: !is_file_exists,
                action: () => {
                  openTextMedia({...item, path} as MediaItem)
                },
              })
            }
            contextMenu.push({
              name: t('context_menu.open_text_file'),
              type: 'item',
              icon: 'file-document-outline',
              disabled: !is_file_exists,
              action: () => {
                openTextMedia({...item, path} as MediaItem, {forceExternal: true})
              },
            })
          }
        }
      }

      if (isPlaylistMedia) {
        if (isSelectMode()) {
          contextMenu.push({type: 'divider'})
        }

        const getMediaIdsForPlaylist = (): number[] => {
          if (isSelectMode()) return [...itemsStore.selection]
          return [item.id]
        }

        const menuPlaylists: ItemContextMenuEntry[] = [
          {
            name: t('playlists.create_playlist'),
            type: 'item',
            icon: 'playlist-plus',
            action: () => {
              dialogsStore.createPlaylistForMedia(getMediaIdsForPlaylist())
            },
          },
        ]

        if ((playlistsStore || []).length > 0) {
          menuPlaylists.push({type: 'divider'})
          menuPlaylists.push(...(playlistsStore || []).map((playlist: Playlist) => ({
            name: String(playlist.name ?? ''),
            type: 'item',
            icon: 'plus',
            action: async () => {
              await addMediaToPlaylist(item.id, playlist.id)
            },
          })))
        }

        contextMenu.push({
          name: t('playlists.add_to_playlist'),
          type: 'menu',
          icon: 'playlist-plus',
          menu: menuPlaylists,
          disabled: isSelectMode() && itemsStore.selection.length === 0,
        })
      }

      if (isImageMediaType(currentMediaType.value)) {
        if (isSelectMode()) {
          contextMenu.push({type: 'divider'})
        }
        contextMenu.push({
          name: t('galleries.add_to_gallery'),
          type: 'item',
          icon: 'image-album',
          disabled: isSelectMode() && itemsStore.selection.length === 0,
          action: () => {
            dialogsStore.openAddToGallery(isSelectMode() ? [...itemsStore.selection] : [item.id])
          },
        })
        contextMenu.push({
          name: t('tags.photos_add_to_tag'),
          type: 'item',
          icon: 'account-box-outline',
          disabled: isSelectMode() && itemsStore.selection.length === 0,
          action: () => {
            dialogsStore.openAddToTagPhotos(isSelectMode() ? [...itemsStore.selection] : [item.id])
          },
        })
      }

      // File location / management
      contextMenu.push({type: 'divider'})
      if (!isSelectMode()) {
        contextMenu.push({
          name: t('context_menu.open_files_folder'),
          type: 'item',
          icon: 'folder-open',
          disabled: !is_file_exists,
          action: () => {
            openPath(mediaPageItemPath(item, type), true)
          },
        })
      }
      contextMenu.push({
        name: t('context_menu.move_file_to'),
        type: 'item',
        icon: 'file-move',
        disabled: (isSelectMode() && itemsStore.selection.length === 0) || !is_file_exists || operationsStore.moving.active,
        action: moveTo,
      })

      contextMenu.push({
        name: t('context_menu.organize_by_tag'),
        type: 'item',
        icon: 'folder-plus',
        disabled: (isSelectMode() && itemsStore.selection.length === 0) || !is_file_exists,
        action: organizeFolderByTag,
      })

      contextMenu.push({type: 'divider'})
    }

    if (!isSelectMode()) {
      if (type === 'media' && isMediaPageItem(item, type)) {
        contextMenu.push({
          name: t('context_menu.copy_name'),
          type: 'item',
          icon: 'content-copy',
          action: copyItemName,
        })
        contextMenu.push({
          name: t('context_menu.copy_path'),
          type: 'item',
          icon: 'content-copy',
          disabled: !mediaPageItemPath(item, type),
          action: copyItemPath,
        })
      } else if (type === 'tag' && isTagPageItem(item, type)) {
        contextMenu.push({
          name: t('context_menu.copy_name'),
          type: 'item',
          icon: 'content-copy',
          action: copyItemName,
        })
      }
    }

    const is_selected = itemsStore.selection.includes(item.id)
    if (!options.singleItem && options.selectionControls !== false) {
      const last = contextMenu[contextMenu.length - 1]
      if (last?.type !== 'divider') {
        contextMenu.push({type: 'divider'})
      }
      contextMenu.push({
        name: is_selected ? t('appbar.buttons.unselect') : t('appbar.buttons.select'),
        icon: is_selected ? 'checkbox-blank-outline' : 'checkbox-marked-outline',
        type: 'item',
        action: (event?: unknown) => toggleSelect(event as MouseEvent),
      })

      contextMenu.push({type: 'divider'})
    }

    contextMenu.push({
      name: t('common.delete'),
      type: 'item',
      icon: 'delete',
      color: 'red',
      disabled: isSelectMode() && itemsStore.selection.length === 0,
      action: deleteItem,
    })

    return contextMenu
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

  const findDuplicatesOfSelection = (mode: string): void => {
    if (!isMediaPageItem(item, type)) return
    const targetMediaIds = [...new Set(itemsStore.selection.map(Number).filter((id) => Number.isFinite(id) && id > 0))]
    if (targetMediaIds.length < 2) {
      findDuplicatesOfItem(mode)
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

      notificationsStore.setNotification({
        type: result.success ? 'success' : result.error === 'not_found' ? 'warning' : 'error',
        title: translateLocal(result.success ? 'scraper.auto_scrape_done' : 'scraper.auto_scrape_failed'),
        text: result.performerName || item.name || '',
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

  const copyItemPath = (): void => {
    if (!isMediaPageItem(item, type)) return
    const locale = settingsStore.locale as Locale
    void copyToClipboard(mediaPageItemPath(item, type), {
      successText: translate('common.copied', {}, locale),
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

    let vals: ParsePathTagEntry[] = []
    let updated: number[] = []
    try {
      const parseResponse = await typedApi.parsePathTags({
        paths: videos.map((entry) => ({path: entry.path, mediaId: entry.id})),
      })
      vals = parseResponse.data || []
    } catch (e) {
      console.error(e)
      for (const video of videos) {
        const parsed = parseFilePath(String(video.path ?? ''), video.id, {
          tags: store.tags,
          assigned: itemsStore.assigned,
        })
        vals = [...vals, ...parsed]
      }
    }

    updated = [...new Set(vals.map((entry) => Number(entry.mediaId)).filter(Boolean))]

    const added: number[] = []
    for (const val of vals) {
      await typedApi.createTagsInMediaOne(val)
        .then(() => {
          added.push(1)
        })
        .catch((e) => {
          console.log(e)
        })
    }
    const locale = settingsStore.locale as Locale
    setNotification({
      type: added.length > 0 ? 'success' : 'info',
      title: translate('notifications_text.parsing_completed', {}, locale),
      text: translate('notifications_text.tags_added_count', {count: added.length}, locale),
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

  const openVideoConversion = async (): Promise<void> => {
    const videos = isSelectMode()
      ? await resolveSelectedMediaItems(itemsStore.selection)
      : (isMediaPageItem(item, type) ? [item] : [])
    const valid = videos.filter((video) => Boolean(video.path))
    if (!valid.length) return
    dialogsStore.openVideoConversion(valid)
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
      const response = await typedApi.suggestTagsFromSimilar({
        mediaIds: ids,
        apply: true,
        tagLimit: 12,
        neighborLimit: 24,
      })
      const applied = Number(response.data?.applied || 0)
      const suggested = Number(response.data?.suggested || 0)
      if (!applied && !suggested) {
        setNotification({
          type: 'info',
          title: tr('context_menu.apply_tags_from_similar'),
          text: tr('context_menu.apply_tags_from_similar_empty'),
          icon: 'tag-plus-outline',
        })
        return
      }
      listSync.getItemsFromDb({ids, type: 'media'})
      setNotification({
        type: applied > 0 ? 'success' : 'info',
        title: tr('context_menu.apply_tags_from_similar'),
        text: tr('context_menu.apply_tags_from_similar_done', {applied, suggested}),
        icon: 'tag-plus-outline',
      })
    } catch (error) {
      console.error('Failed to apply tags from similar media:', error)
      setNotification({
        type: 'error',
        title: tr('context_menu.apply_tags_from_similar'),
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
          useLlmTitles: true,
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

  const moveTo = (): void => {
    if (!is_file_exists) return

    let ids = [item.id]
    if (isSelectMode()) ids = itemsStore.selection

    const cb = (id?: number): void => {
      if (id == null) return
      listSync.getItemsFromDb({
        ids: [id],
        type: 'media',
      })
    }

    operationsStore.moving.dialog = true
    operationsStore.moving.ids = ids
    operationsStore.moving.items = null
    operationsStore.moving.folderPath = path.dirname(mediaPageItemPath(item, type))
    operationsStore.moving.callback = cb
  }

  const organizeFolderByTag = (): void => {
    if (!is_file_exists) return

    let ids = [item.id]
    if (isSelectMode()) {
      ids = itemsStore.selection
    }
    operationsStore.create_folder_move_media.ids = ids
    operationsStore.create_folder_move_media.dialog = true
  }

  const addMediaToPlaylist = async (mediaId: number, playlistId: number): Promise<void> => {
    const arr: Array<{ mediaId: number; playlistId: number }> = []
    if (isSelectMode()) {
      arr.push(...itemsStore.selection.map((id) => ({
        mediaId: id,
        playlistId,
      })))
    } else {
      arr.push({
        mediaId,
        playlistId,
      })
    }

    for (const data of arr) {
      try {
        await typedApi.addMediaToPlaylist(data)
      } catch (e) {
        console.error(e)
      }
    }

    itemsStore.isSelect = false
    listSync.getItemsFromDb({
      ids: itemsStore.selection,
      type: 'media',
    })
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
     * Select-all style deletes can cover 100k+ media. One request per item is far too slow
     * and gives no feedback, so ids go to the server in batches (one transaction each),
     * the list shrinks as batches finish and a progress notification can be stopped.
     */
    const runMediaBatchDelete = async ({
      ids,
      withFile,
      permanent,
    }: {
      ids: number[]
      withFile: boolean
      permanent: boolean
    }): Promise<void> => {
      const total = ids.length
      let jobId: string | null = null
      let cancelled = false

      // Clear selection up front so the same ids cannot be submitted twice while this runs.
      itemsStore.selection = []
      itemsStore.selected_last = null
      itemsStore.isSelect = false

      /** Follows one server job (new or resumed) to its end and reports the outcome. */
      const follow = async (begin: () => Promise<BulkJobSnapshot>): Promise<void> => {
        cancelled = false
        const progressId = total > 500
          ? notificationsStore.setNotification({
            type: 'info',
            icon: 'delete-outline',
            title: translate(
              permanent ? 'notifications_text.items_delete_progress' : 'notifications_text.items_trash_progress',
              {},
              locale,
            ),
            text: `0 / ${total}`,
            timeout: 0,
            progressPercent: 0,
            actions: [
              {
                id: 'delete-stop',
                text: translate('notifications_text.items_delete_stop', {}, locale),
                close: true,
                action: () => {
                  cancelled = true
                  if (jobId) void typedApi.stopMediaDeleteJob(jobId).catch(error => console.error(error))
                },
              },
            ],
          })
          : null

        let job: BulkJobSnapshot | null = null
        try {
          job = await begin()
          jobId = job.id
          if (cancelled) void typedApi.stopMediaDeleteJob(job.id).catch(error => console.error(error))
          while (job.status === 'running' || job.status === 'stopping') {
            await new Promise(resolve => setTimeout(resolve, 400))
            job = (await typedApi.getMediaDeleteJob(job.id)).data
            if (progressId != null) {
              notificationsStore.updateNotification(progressId, {
                text: `${job.processed} / ${job.total}`,
                progressPercent: Math.round((job.processed / Math.max(1, job.total)) * 100),
              })
            }
          }
        } catch (e) {
          // Lost contact with the server: keep everything that was not confirmed deleted.
          console.error(e)
          job = null
        }
        if (progressId != null) notificationsStore.closeNotification(progressId)

        const doneIds = job?.doneIds ?? []
        const failedIds = job?.failedIds ?? ids
        const doneSet = new Set(doneIds)
        const failedSet = new Set(failedIds)
        const remainingIds = ids.filter(id => !doneSet.has(id) && !failedSet.has(id))
        if (doneIds.length) listSync.removeEntitiesFromState({ids: doneIds, type})
        itemsStore.selection = [...new Set([...failedIds.filter(id => !doneSet.has(id)), ...remainingIds])]
        itemsStore.selectionAnchor = null
        itemsStore.isSelect = itemsStore.selection.length > 0

        // Continue what was not reached and retry only what failed, on the same server job.
        const resumeAction = job && (job.status === 'stopped' || job.failedCount > 0)
          ? [{
            id: 'delete-resume',
            text: translate(
              job.status === 'stopped' ? 'notifications_text.items_delete_continue' : 'notifications_text.items_delete_retry',
              {},
              locale,
            ),
            close: true,
            action: () => {
              const id = job!.id
              void follow(async () => (await typedApi.resumeMediaDeleteJob(id)).data)
            },
          }]
          : undefined

        if (cancelled || job?.status === 'stopped') {
          notificationsStore.setNotification({
            type: 'warning',
            title: translate('notifications_text.items_delete_stopped', {}, locale),
            text: translate('notifications_text.items_delete_stopped_count', {done: doneIds.length, total}, locale),
            timeout: 0,
            actions: resumeAction,
          })
        } else if (failedIds.length) {
          notificationsStore.setNotification({
            type: 'warning',
            title: translate('notifications_text.items_delete_failed', {}, locale),
            text: translate('notifications_text.items_delete_failed_count', {count: failedIds.length}, locale),
            timeout: 0,
            actions: resumeAction,
          })
        } else {
          notificationsStore.setNotification({
            type: 'info',
            title: !permanent
              ? translate('notifications_text.items_moved_to_trash', {}, locale)
              : translate('notifications_text.items_deleted', {}, locale),
            text: translate('notifications_text.items_delete_summary', {count: doneIds.length}, locale),
          })
        }

        eventBus.emit('update:watcher')
      }

      await follow(async () => (await typedApi.startMediaDeleteJob({ids, with_file: withFile, permanent})).data)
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

      if (type === 'media' && bulkSelection && !deleteZipGallery) {
        await runMediaBatchDelete({ids: [...ids], withFile, permanent})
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
            : deleted_items_names.join(', '),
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

    if (type === 'media' && bulkSelection && selectedIds.length > 1) {
      // Show the real consequences (also for pages not loaded) before the user confirms.
      const scope = itemsStore.filterSelectionScope
      const wholeFilter = scope && scope.revision === itemsStore.selectionRevision && scope.count === selectedIds.length
        ? scope.filter
        : null
      const baseText = dialogsStore.confirm.text
      const request = wholeFilter
        ? typedApi.getMediaFilterSelectionStats(wholeFilter).then(response => response.data)
        : (async () => {
          const total = {count: 0, filesize: 0, missing: 0, unknownSize: 0}
          for (let offset = 0; offset < selectedIds.length; offset += 5000) {
            const {data} = await typedApi.getMediaSelectionStats(selectedIds.slice(offset, offset + 5000))
            total.count += data.count
            total.filesize += data.filesize
            total.missing += data.missing
            total.unknownSize += data.unknownSize
          }
          return total
        })()
      void request.then(data => {
        if (!dialogsStore.confirm.show || dialogsStore.confirm.text !== baseText) return
        dialogsStore.confirm.text = `${baseText}\n${translate('media.delete_impact', {
          count: data.count,
          size: getReadableFileSize(data.filesize),
          missing: data.missing,
        }, locale)}`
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
      await typedApi.openInExternalPlayer({
        path: mediaPath,
        player,
        mediaId: Number(item.id) || undefined,
      })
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
