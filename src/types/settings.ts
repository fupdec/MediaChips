import { defaultThemePalette } from '@shared/recommendedThemePalettes'
export type { DatabaseSizesResponse, BackupEntry } from '@shared/api/responses'

export type DatabaseEntry = {
  id: string
  name: string
  active: boolean
  createdAt: number
  icon?: string
}

export type MissingMediaStatus = {
  total: number
  missing: number | null
  withHash: number | null
  withoutHash: number | null
}

export type MissingMediaMatch = {
  id: string | number
  confidence: 'hash' | 'size' | string
  newPath: string
  oldPath: string
  candidatePaths?: string[]
  ambiguous?: boolean
}

export type MissingMediaSummary = {
  scanned: number
  matched: number
  missing: number
  stopped: boolean
}

export type MissingMediaSearchEvent =
  | {type: 'phase'; phase: string}
  | {
    type: 'progress'
    phase?: string
    scanned?: number
    matched?: number
    missing?: number
    current?: string
    total?: number
    processed?: number
  }
  | { type: 'match'; match: MissingMediaMatch }
  | {
    type: 'complete'
    matches?: MissingMediaMatch[]
    scanned?: number
    matched?: number
    missing?: number
    stopped?: boolean
  }
  | { type: 'error'; message?: string }

export type RelinkMissingMediaResponse = {
  updated?: number
}

export type ParseLibraryTagsStatus = {
  totalMedia: number
  parserMetas: Array<{ id: number; name: string }>
  parserTags: number
}

export type ParseLibraryTagsPreviewTag = {
  tagId: number
  metaId: number
  tagName: string
  metaName: string
  isNew: boolean
  willCreate?: boolean
}

export type ParseLibraryTagsPreviewItem = {
  mediaId: number
  path: string
  tags: ParseLibraryTagsPreviewTag[]
}

export type ParseLibraryTagsSummary = {
  totalMedia: number
  mediaWithNewTags: number
  totalNewTags: number
  totalProposedTags: number
  stopped: boolean
}

export type ParseLibraryTagsSearchEvent =
  | { type: 'progress'; processed?: number; total?: number; current?: string }
  | { type: 'item'; item: ParseLibraryTagsPreviewItem }
  | {
    type: 'complete'
    summary?: ParseLibraryTagsSummary
    items?: ParseLibraryTagsPreviewItem[]
  }
  | { type: 'error'; message?: string }

export type ApplyParseLibraryTagsResponse = {
  applied?: number
}

export type SettingsState = {
  allowLanAccess: string
  passwordProtection: string
  phrase: string
  passwordHint: string
  /** Idle minutes before auto-lock; '0' disables. Requires passwordProtection. */
  autoLockIdleMinutes: string
  videoPreviewEnabled: string
  videoPreviewStatic: string
  videoPreviewHover: string
  delayVideoPreview: string
  appColorLightHeader: string
  appColorLightPrimary: string
  appColorLightSecondary: string
  appColorDarkHeader: string
  appColorDarkPrimary: string
  appColorDarkSecondary: string
  headerGradientLight: string
  headerGradientDark: string
  darkMode: string
  neutralTheme: string
  headerGradient: string
  colorScroll: string
  textFont: string
  headerFont: string
  bottomBar: string
  /**
   * @deprecated Always-on browser layout. Kept for settings DB compatibility.
   * Classic layout has been removed.
   */
  browserLayout: string
  /** '1' when the browser-layout inspector panel is collapsed. */
  inspectorCollapsed: string
  /**
   * '1' — full interface (tag categories, markers, tabs, condition filters, maintenance).
   * '0' — simple interface for everyday use. New and upgraded databases are seeded with '1'
   * (see api/db/seedDefaults.ts); users can still turn simple mode on in Settings.
   */
  advancedUi: string
  /**
   * '1' — inspector shows the inline edit form.
   * '0' — inspector shows read-only details (classic view).
   */
  inspectorInlineEdit: string
  /**
   * '1' — items control deck stays sticky above the grid while scrolling.
   * '0' — deck scrolls away with the page.
   */
  stickyControlDeck: string
  /** Enlarge the context-menu target card over a blurred background. */
  contextMenuCardPreview: string
  /** '1' when the browser-layout sidebar is collapsed. */
  sidebarCollapsed: string
  /**
   * '1' — experimental window chrome without the top app bar: utilities in the sidebar
   * header (or in that header with bottom-bar navigation), page actions and tabs above the content.
   */
  sidebarChrome: string
  showPlaylistsInNavigation: string
  showMarkersInNavigation: string
  /**
   * JSON order/visibility for Library sidebar items
   * (`home`, `folders`, `playlists`, `markers`, `media-{id}`).
   */
  library_nav_config: string
  /** '1' shows Trash in the app bar and sidebar / bottom navigation. */
  showTrashInNavigation: string
  /** Show the optional change-history button in the app bar. */
  showHistoryInAppBar: string
  /** '1' lists open tabs in the sidebar instead of the header (sidebar navigation only). */
  tabsInSidebar: string
  numberOfPagesLimit: string
  gapSize: string
  /** Slideshow step interval in seconds for the image viewer. */
  imageSlideshowInterval: string
  /** '1' loops slideshow from the start after the last image. */
  imageSlideshowLoop: string
  /** Virtualized media card grids: '0' off, '1' always on, '2' auto (large result sets only). */
  virtualImageGrid: string
  openUnsupportedVideoInSystemPlayer: string
  isPlayVideoInSystemPlayer: string
  typingFiltersDefault: string
  watchFolders: string
  selectedDisk: string
  zoom: string
  checkForUpdatesAtStartup: string
  startupHealthNotifications: string
  /** '1' retries an empty search as typed in another keyboard layout ("ыац" -> "sfw"). */
  searchLayoutCorrection: string
  showIconsOfMetaInEditingDialog: string
  /** '1' expands the media/tag overview panel in editing dialogs. */
  editingOverviewExpanded: string
  mixedTagsInputInEditingDialog: string
  showEmptyMetaValueInCard: string
  showHeaderImageAboveProfile: string
  showExperimentalFeatures: string
  showSavedFilters: string
  /**
   * '1' shows the A–Z first-letter bar on tag pages.
   * '0' hides it (and clears an active letter filter).
   */
  showAlphabetFilter: string
  /**
   * '1' shows the color swatch bar on tag pages whose category has colors enabled.
   * '0' hides it (and clears an active color filter).
   */
  showColorFilter: string
  showAdultContent: string
  enabledPlugins: string
  /** One-shot migration marker for default enabledPlugins upgrades. */
  enabledPluginsSchemaVersion: string
  tpdbApiKey: string
  tmdbApiKey: string
  tmdbPersonMetaId: string
  /** Template for renaming the original file after a scraper apply, e.g. "{title} ({year})". */
  scraperRenameTemplate: string
  /** '1' = scraper dialogs pre-tick "Rename file". */
  scraperRenameByDefault: string
  jellyfinBaseUrl: string
  jellyfinApiKey: string
  jellyfinLibraryIds: string
  jellyfinCreateMissingMedia: string
  jellyfinLastSyncAt: string
  jellyfinLastSyncSummary: string
  jellyfinLastPushAt: string
  jellyfinLastPushSummary: string
  stashDbPath: string
  stashGraphqlUrl: string
  stashApiKey: string
  stashCreateMissingMedia: string
  stashLastSyncAt: string
  stashLastSyncSummary: string
  stashLastPushAt: string
  stashLastPushSummary: string
  scraperPerformerGender: string
  sceneAutoApplyOnExactMatch: string
  sceneAutoApplyTextMatches: string
  sceneAutoIdentifyNewMedia: string
  sceneAutoApplyOnlyEmpty: string
  scenePerformerEnrich: string
  sceneStudioEnrich: string
  sceneAutoApplyPoster: string
  sceneScraperImportMarkers: string
  sceneScraperMarkerMetaId: string
  sfwMode: string
  registration: string
  databaseVersion: string
  restorePlaybackTime: string
  locale: string
  remoteOshashBackground: string
  copyDiscoveryOnImport: string
  duplicatesCheckOnAdd: string
  copyDiscoveryOnFolderUpdate: string
  copyDiscoveryOnReconnect: string
  duplicateSimilarityPolicy: string
  copyVerificationSha256: string
  transcodeUnsupportedFormats: string
  transcodeMaxHeight: string
  transcodeCacheMaxGb: string
  nativePlayer: string
  conversionCodec: string
  conversionResolution: string
  conversionQuality: string
  conversionDestination: string
  conversionDeleteOriginal: string
  conversionCompatibilityTest: string
  ratingAndFavoriteInCard: string
  group_chips_in_card_description: string
  mute_card_tag_colors: string
  show_preset_metadata_in_card: string
  /** JSON category IDs for video markers; null includes all categories. */
  marker_tag_categories: string
  /** '1' shows the bookmark icon overlay on media cards. */
  show_bookmark_on_card: string
  /** '1' shows resolution badges on video/image thumbnails. */
  show_remote_source_badge: string
  show_thumb_resolution: string
  count_number_of_views: string
  meta_sort_mode: string
  meta_group_by: string
  system_dark_mode: string
  open_player_in_separate_window: string
  show_quick_action_button: string
  play_sound_on_video_preview: string
  big_video_preview: string
  big_video_preview_delay: string
  big_video_preview_size: string
  /** '1' shows full title/meta plate beside fixed-height media cards on hover. */
  card_hover_meta_plate: string
  show_salutation: string
  show_ip_at_home_screen: string
  onboardingCompleted: string
  onboardingStep: string
  onboardingPaused: string
  /**
   * One-shot library profile suggestion: '' | 'dismissed' |
   * 'applied:adult' | 'applied:movies' | 'applied:photos'.
   */
  libraryProfileSuggestion: string
  home_widgets_config: string
  show_alert_new_tool_words: string
  show_default_meta_outlined: string
  show_default_meta_label: string
  show_default_meta_filesize: string
  show_default_meta_duration: string
  show_default_meta_resolution: string
  show_default_meta_ext: string
  show_default_meta_codec: string
  show_default_meta_bitrate: string
  show_default_meta_fps: string
  show_default_meta_number_media: string
  show_default_meta_number_views: string
  default_meta_chip_variant: string
  'pathParser.useML': string
  'pathParser.similarityThreshold': string
  'pathParser.folderWeight': string
  'pathParser.clusterThreshold': string
  'pathParser.preferLongestMatch': string
  'pathParser.matchPrecision': string
  defaultTagCategoryId: string
  tagSuggestionBanList: string
  'faceMatch.performerMetaId': string
  'faceMatch.minConfidence': string
  'faceMatch.candidateLimit': string
  'faceMatch.mode': string
  'faceMatch.matchAfterDetect': string
  'faceMatch.autoBlindTags': string
  'faceMatch.embedModelId': string
  'faceDetect.minScore': string
  'faceDetect.framesPerVideo': string
  'faceDetect.genderFilter': string
  'localAi.enabled': string
}

export const defaultSettingsState = (): SettingsState => ({
  allowLanAccess: '0',
  passwordProtection: '0',
  phrase: '',
  passwordHint: '',
  autoLockIdleMinutes: '0',
  videoPreviewEnabled: '0',
  videoPreviewStatic: 'thumb',
  videoPreviewHover: 'video',
  delayVideoPreview: '0',
  // Default theme = the 'default' recommended palette (violet + amber)
  appColorLightHeader: defaultThemePalette.light.header,
  appColorLightPrimary: defaultThemePalette.light.primary,
  appColorLightSecondary: defaultThemePalette.light.secondary,
  appColorDarkHeader: defaultThemePalette.dark.header,
  appColorDarkPrimary: defaultThemePalette.dark.primary,
  appColorDarkSecondary: defaultThemePalette.dark.secondary,
  headerGradientLight: `linear-gradient(to right, ${defaultThemePalette.light.header}, ${defaultThemePalette.light.headerEnd})`,
  headerGradientDark: `linear-gradient(to right, ${defaultThemePalette.dark.header}, ${defaultThemePalette.dark.headerEnd})`,
  darkMode: '0',
  neutralTheme: '0',
  headerGradient: '1',
  colorScroll: '0',
  textFont: 'Roboto',
  headerFont: 'Roboto',
  bottomBar: '0',
  browserLayout: '1',
  inspectorCollapsed: '0',
  // Frontend fallback matches the server seed (full interface for new databases).
  advancedUi: '1',
  inspectorInlineEdit: '1',
  stickyControlDeck: '1',
  contextMenuCardPreview: '1',
  sidebarCollapsed: '0',
  sidebarChrome: '1',
  showPlaylistsInNavigation: '1',
  showMarkersInNavigation: '1',
  library_nav_config: '',
  showTrashInNavigation: '1',
  showHistoryInAppBar: '0',
  tabsInSidebar: '0',
  numberOfPagesLimit: '7',
  gapSize: '2',
  imageSlideshowInterval: '4',
  imageSlideshowLoop: '0',
  virtualImageGrid: '2',
  openUnsupportedVideoInSystemPlayer: '0',
  isPlayVideoInSystemPlayer: '0',
  typingFiltersDefault: '0',
  watchFolders: '0',
  selectedDisk: '',
  zoom: '1',
  checkForUpdatesAtStartup: '1',
  startupHealthNotifications: '1',
  searchLayoutCorrection: '1',
  showIconsOfMetaInEditingDialog: '1',
  editingOverviewExpanded: '0',
  mixedTagsInputInEditingDialog: '0',
  showEmptyMetaValueInCard: '1',
  showHeaderImageAboveProfile: '1',
  showExperimentalFeatures: '0',
  showSavedFilters: '1',
  showAlphabetFilter: '1',
  showColorFilter: '1',
  showAdultContent: '0',
  enabledPlugins: '["mediachips.adult","mediachips.stash","mediachips.jellyfin","mediachips.plex","mediachips.emby","mediachips.tmdb"]',
  /** '0' until first bootstrap migration persists the current schema. */
  enabledPluginsSchemaVersion: '0',
  tpdbApiKey: '',
  tmdbApiKey: '',
  tmdbPersonMetaId: '',
  scraperRenameTemplate: '{title} ({year})',
  scraperRenameByDefault: '0',
  jellyfinBaseUrl: '',
  jellyfinApiKey: '',
  jellyfinLibraryIds: '[]',
  jellyfinCreateMissingMedia: '0',
  jellyfinLastSyncAt: '',
  jellyfinLastSyncSummary: '',
  jellyfinLastPushAt: '',
  jellyfinLastPushSummary: '',
  stashDbPath: '',
  stashGraphqlUrl: '',
  stashApiKey: '',
  stashCreateMissingMedia: '0',
  stashLastSyncAt: '',
  stashLastSyncSummary: '',
  stashLastPushAt: '',
  stashLastPushSummary: '',
  scraperPerformerGender: 'Female',
  sceneAutoApplyOnExactMatch: '0',
  sceneAutoApplyTextMatches: '0',
  sceneAutoIdentifyNewMedia: '0',
  sceneAutoApplyOnlyEmpty: '1',
  scenePerformerEnrich: '1',
  sceneStudioEnrich: '1',
  sceneAutoApplyPoster: '1',
  sceneScraperImportMarkers: '1',
  sceneScraperMarkerMetaId: '',
  sfwMode: '0',
  registration: '',
  databaseVersion: '',
  restorePlaybackTime: '1',
  locale: 'en',
  remoteOshashBackground: '1',
  copyDiscoveryOnImport: '1',
  duplicatesCheckOnAdd: '1',
  copyDiscoveryOnFolderUpdate: '1',
  copyDiscoveryOnReconnect: '1',
  duplicateSimilarityPolicy: '',
  copyVerificationSha256: '0',
  transcodeUnsupportedFormats: '1',
  transcodeMaxHeight: '1080',
  transcodeCacheMaxGb: '5',
  nativePlayer: '0',
  conversionCodec: 'auto',
  conversionResolution: '1080',
  conversionQuality: 'balanced',
  conversionDestination: '',
  conversionDeleteOriginal: '0',
  conversionCompatibilityTest: '',
  ratingAndFavoriteInCard: '0',
  group_chips_in_card_description: '1',
  mute_card_tag_colors: '1',
  show_preset_metadata_in_card: '1',
  marker_tag_categories: 'null',
  show_bookmark_on_card: '1',
  show_remote_source_badge: import.meta.env.DEV ? '1' : '0',
  show_thumb_resolution: '1',
  count_number_of_views: '1',
  meta_sort_mode: 'menu',
  meta_group_by: 'none',
  system_dark_mode: '1',
  open_player_in_separate_window: '1',
  show_quick_action_button: '0',
  play_sound_on_video_preview: '1',
  big_video_preview: '1',
  big_video_preview_delay: '2000',
  big_video_preview_size: 'full_height',
  card_hover_meta_plate: '0',
  show_salutation: '1',
  show_ip_at_home_screen: '1',
  onboardingCompleted: '0',
  onboardingStep: '0',
  onboardingPaused: '0',
  libraryProfileSuggestion: '',
  home_widgets_config: '',
  show_alert_new_tool_words: '1',
  show_default_meta_outlined: '1',
  show_default_meta_label: '1',
  show_default_meta_filesize: '0',
  show_default_meta_duration: '0',
  show_default_meta_resolution: '0',
  show_default_meta_ext: '0',
  show_default_meta_codec: '0',
  show_default_meta_bitrate: '0',
  show_default_meta_fps: '0',
  show_default_meta_number_media: '0',
  show_default_meta_number_views: '0',
  default_meta_chip_variant: 'flat',
  'pathParser.useML': 'true',
  'pathParser.similarityThreshold': '0.75',
  'pathParser.folderWeight': '1.5',
  'pathParser.clusterThreshold': '0.88',
  'pathParser.preferLongestMatch': 'true',
  'pathParser.matchPrecision': '0.5',
  defaultTagCategoryId: '',
  tagSuggestionBanList: '[]',
  'faceMatch.performerMetaId': '',
  'faceMatch.minConfidence': '0.55',
  'faceMatch.candidateLimit': '10',
  'faceMatch.mode': 'suggest',
  'faceMatch.matchAfterDetect': '1',
  'faceMatch.autoBlindTags': '0',
  'faceMatch.embedModelId': 'insightface-r50-scrfd-kps-v1',
  'faceDetect.minScore': '0.5',
  'faceDetect.framesPerVideo': '6',
  'faceDetect.genderFilter': 'both',
  'localAi.enabled': '0',
})
