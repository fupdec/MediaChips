<script setup lang="ts">
const {tooltipLocation} = defineProps<{
  /** Set in the sidebar, where every button shows its tooltip on the same side. */
  tooltipLocation?: 'bottom' | 'end'
}>()
import SettingsSegmentedControl from '@/components/ui/SettingsSegmentedControl.vue'
import {ref, computed, nextTick, onMounted, onBeforeUnmount, watch, triggerRef} from 'vue'
import Documentation from '@/assets/Documentation'
import {localizeDocumentation} from '@/assets/DocumentationTranslations'
import {buildDocumentationSearchItems} from '@/utils/documentationSearch'
import {useSettingsSearch} from '@/composable/useSettingsSearch'
import {highlightSettingsMatch, settingsMatchContext, searchSettings, type SettingsSearchItem} from '@/utils/settingsNavigation'
import {isLayoutCorrectionEnabled, keyboardLayoutAlternatives, matchWithLayoutFallback} from '@/utils/keyboardLayoutQuery'
import {useRouter} from 'vue-router'
import {useHotkey} from 'vuetify'
import {useI18n} from 'vue-i18n'
import {typedApi} from '@/services/typedApi'
import {registerAppShellHandler, useAppShell} from '@/composable/appShell'
import AppBarButton from '@/components/app/appbar/AppBarButton.vue'
import GlobalSearchCommands from '@/components/app/appbar/GlobalSearchCommands.vue'
import GlobalSearchLayoutNotice from '@/components/app/appbar/GlobalSearchLayoutNotice.vue'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {usePlayerStore} from '@/stores/player'
import {useContextMenu} from '@/stores/contextMenu'
import {anchorRectFromEvent, tagCardMenuFields} from '@/components/app/contextMenuDetail'
import {useImageViewerStore} from '@/stores/imageViewer'
import {useSettingsStore} from '@/stores/settings'
import {useNotificationsStore} from '@/stores/notifications'
import useItemContextMenu from '@/composable/ItemContextMenu'
import {getMediaTypeName} from '@/utils/mediaTypeI18n'
import {getDefaultMediaTypeId, isVideoMediaType} from '@/utils/mediaType'
import {resolveOpenMediaKind} from '@/utils/openMediaKind'
import {openTextMedia} from '@/utils/openTextMedia'
import {openComic} from '@/utils/openComic'
import {useOpenMediaList} from '@/utils/openMediaList'
import {beginLibraryReveal} from '@/utils/libraryReveal'
import {highlightGlobalSearchText} from '@/services/formatUtils'
import {debounce} from '@/utils/debounce'
import {navigateAfterDialogClose} from '@/utils/dialogNavigation'
import {hideHoverImage, showHoverImage} from '@/services/hoverService'
import {checkFileExists} from '@/services/fileService'
import {setNotification} from '@/services/notificationService'
import {formatNlMixSeekTime} from '@/services/nlPlaylistMix'
import {
  buildSemanticPlaylist,
  hasUsableSceneSeek,
  parseSemanticHits,
  pickFirstSeekableInTopN,
} from '@/services/semanticScenePlay'
import {useGlobalSearchSemantic} from '@/composable/useGlobalSearchSemantic'
import {useNlMixPlayback} from '@/composable/useNlMixPlayback'
import type { ContextMenuEntry, MediaItem, Meta, Tag } from '@/types/stores'
import type {CommandPaletteCommand} from '@/composable/commandPaletteCommands'
import {useProFeatureGate} from '@/composable/useProFeatureGate'
import {
  buildFlatResults,
  buildMediaGroups,
  buildTagGroups,
  getMatchedBookmarkText,
  getMatchedContentText,
  getMatchedSynonymsText,
  getMatchedTags,
  matchedTagChipLabel,
  navigableRowIndices,
  selectionAfterUpdate,
  normalizeSearchMedia,
  normalizeSearchTags,
  shouldShowMatchedBookmark,
  shouldShowMatchedContent,
  shouldShowMatchedSynonyms,
  sortGroups,
  type FlatResultRow,
  type GlobalSearchMedia,
  type GlobalSearchTag,
  type MatchedSearchTag,
  type SearchGroup,
} from '@/utils/globalSearchResults'
import {loadRecentQueries, rememberRecentQuery} from '@/utils/globalSearchRecent'
import {useInlineAutoContinue} from '@/composable/useInlineAutoContinue'

type PinnedSearchTag = {
  id: number
  name: string
  metaId?: number | null
}

const {t, locale} = useI18n()
const router = useRouter()
const {openMediaList} = useOpenMediaList()

const app = useAppStore()
const itemsStore = useItemsStore()
const playerStore = usePlayerStore()
const imageViewerStore = useImageViewerStore()
const contextMenuStore = useContextMenu()
const settingsStore = useSettingsStore()
const proGate = useProFeatureGate()
const meta = computed(() => app.meta)
const mediaTypes = computed(() => app.mediaTypes)

const dialog = ref(false)
const paletteMode = ref<'search' | 'commands'>('search')
const query = ref('')
const loading = ref(false)
const results = ref<SearchGroup[]>([])
const expandedGroupIds = ref<Set<string>>(new Set())
const searchInput = ref<HTMLInputElement | null>(null)
const commandsPanel = ref<{
  moveActive: (delta: number) => void
  runActive: () => Promise<void>
  resetActive: () => void
} | null>(null)
const resultsScroller = ref<{ scrollToIndex: (index: number) => void } | null>(null)
const selectedIndex = ref(-1)
const pinnedTags = ref<PinnedSearchTag[]>([])
const inputFocused = ref(false)
const localAiReady = ref(false)
const aiBusy = ref(false)
const aiExplanation = ref('')
const aiError = ref('')
const recentQueries = ref<string[]>(loadRecentQueries())
/** Setup diagnostics stay folded until asked for, or until a scene search needs explaining. */
const healthDetailsOpen = ref(false)
const showHealthDetails = computed(() => healthDetailsOpen.value || Boolean(semanticHealth.value?.searched))
const semanticSearchGeneration = ref(0)

const isCommandsMode = computed(() => paletteMode.value === 'commands')
const isSearchMode = computed(() => paletteMode.value === 'search')

const NAVIGATION_RESULT_LIMIT = 20
const {items: settingsSearchItems} = useSettingsSearch()
const documentationSearchItems = computed(() => buildDocumentationSearchItems(localizeDocumentation(Documentation, locale.value)))
// Settings and docs share one effective query, so a wrong-layout query ("ыац") falls back to "sfw" for both
// and highlighting uses the query that actually matched.
const layoutCorrectionEnabled = computed(() => isLayoutCorrectionEnabled(settingsStore.searchLayoutCorrection))
const navigationMatch = computed(() => {
  if (!isSearchMode.value || pinnedTags.value.length) return {query: query.value, corrected: false, settings: [], documentation: []}
  const {query: matchedQuery, results, corrected} = matchWithLayoutFallback(query.value, (q) => {
    const settings = searchSettings(settingsSearchItems.value, q).slice(0, NAVIGATION_RESULT_LIMIT)
    const documentation = searchSettings(documentationSearchItems.value, q).slice(0, NAVIGATION_RESULT_LIMIT)
    return settings.length || documentation.length ? [{settings, documentation}] : []
  }, {locale: locale.value, enabled: layoutCorrectionEnabled.value})
  return {query: matchedQuery, corrected, settings: results[0]?.settings ?? [], documentation: results[0]?.documentation ?? []}
})
const navigationQuery = computed(() => navigationMatch.value.query)
const settingsMatches = computed(() => navigationMatch.value.settings)
const documentationMatches = computed(() => navigationMatch.value.documentation)
const appShell = useAppShell()

const inputPlaceholder = computed(() => {
  if (isCommandsMode.value) return t('commandPalette.placeholder')
  return pinnedTags.value.length ? '' : t('globalSearch.enterUnified')
})

const headerTitle = computed(() =>
  isCommandsMode.value ? t('commandPalette.title') : t('appbar.globalSearch'),
)

let abortController: AbortController | null = null
let aiAbortController: AbortController | null = null
let aiCaptionTimer: ReturnType<typeof setTimeout> | null = null
const RESULT_LIMIT = 50
const SEMANTIC_RESULT_LIMIT = 500
const GROUP_PREVIEW_LIMIT = 20
const ROW_HEIGHT = 36
const RESULTS_MAX_HEIGHT = 570
const HIGHLIGHT_CACHE_MAX = 512

const highlightCache = new Map<string, string>()
let cachedHighlightQuery = ''
/** Query the current media/tag results came from; differs from the typed one after a keyboard-layout fallback. */
let mediaSearchQuery = ''
/** Set when the media/tag results came from a keyboard-layout correction of the typed query. */
const mediaCorrectedQuery = ref('')
/** Corrected queries behind the visible results, shown so the user knows why "ыац" found "SFW". */
const layoutCorrectedQueries = computed(() => {
  if (!isSearchMode.value || !query.value.trim()) return []
  const queries = new Set<string>()
  if (navigationMatch.value.corrected && (settingsMatches.value.length || documentationMatches.value.length)) {
    queries.add(navigationMatch.value.query)
  }
  if (mediaCorrectedQuery.value && results.value.length) queries.add(mediaCorrectedQuery.value)
  return [...queries]
})

function openLayoutCorrectionSettings() {
  closeThenNavigate(() => { void router.push({path: '/settings', query: {tab: 'general', section: 'behavior'}}) })
}

function clearHighlightCache(): void {
  highlightCache.clear()
  cachedHighlightQuery = ''
}

function cacheHighlight(text: string, highlighted: string): void {
  if (highlightCache.has(text)) {
    highlightCache.delete(text)
  }
  highlightCache.set(text, highlighted)

  while (highlightCache.size > HIGHLIGHT_CACHE_MAX) {
    const oldest = highlightCache.keys().next().value
    if (oldest === undefined) break
    highlightCache.delete(oldest)
  }
}

watch(query, (value) => {
  const trimmed = value.trim()
  if (trimmed !== cachedHighlightQuery) {
    clearHighlightCache()
    cachedHighlightQuery = trimmed
  }
})

const totalResults = computed(() =>
  results.value.reduce((sum, group) => sum + group.data.length, 0) + settingsMatches.value.length + documentationMatches.value.length,
)

function visibleGroupCount(group: SearchGroup) {
  return expandedGroupIds.value.has(group.group_id)
    ? group.data.length
    : Math.min(group.data.length, GROUP_PREVIEW_LIMIT)
}

const flatResults = computed((): FlatResultRow[] => buildFlatResults({
  groups: results.value,
  sectioned: pinnedTags.value.length > 0,
  visibleCount: visibleGroupCount,
  settings: settingsMatches.value,
  documentation: documentationMatches.value,
  titles: {
    tags: t('globalSearch.sectionTags'),
    filtered: t('globalSearch.sectionFiltered'),
    settings: t('common.settings'),
    documentation: t('documentation.title'),
  },
}))

// Settings and docs are listed at once, media and tags after the debounce: keep the row picked in between.
watch(flatResults, (rows, previous) => {
  if (selectedIndex.value < 0) return
  const next = selectionAfterUpdate(previous, rows, selectedIndex.value)
  if (next === selectedIndex.value) return
  selectedIndex.value = next
  if (next >= 0) scrollSelectedIntoView()
}, {flush: 'sync'})

const resultsScrollHeight = computed(() => {
  const contentHeight = flatResults.value.length * ROW_HEIGHT
  return Math.min(Math.max(contentHeight, 120), RESULTS_MAX_HEIGHT)
})

const navigableIndices = computed(() => navigableRowIndices(flatResults.value))

const hasActiveSearch = computed(() =>
  Boolean(query.value.trim() || pinnedTags.value.length),
)

const {
  healthFix,
  semanticHealth,
  semanticModelReady,
  semanticHasPreviews,
  semanticHasIndex,
  semanticPendingCount,
  semanticChecklist,
  semanticTranslatedCaption,
  semanticEmptyHint,
  semanticExamples,
  showSemanticExamples,
  showSemanticHealthPanel,
  showSemanticClipSettingsCta,
  showVisualSetupHintRestore,
  dismissVisualSetupHint,
  restoreVisualSetupHint,
  runSemanticExample,
  resolveSemanticMediaTypeId,
  refreshSemanticHealth,
  openSemanticSettings,
  setupVisualSearchFull,
  setupVisualSearchQuick,
  enableSceneJump,
  visualSearchQuickSampleSize,
} = useGlobalSearchSemantic({dialog, query, loading, hasActiveSearch, searchSemantic})

const showRecentQueries = computed(() =>
  isSearchMode.value
  && !loading.value
  && !hasActiveSearch.value
  && !semanticHealth.value?.searched
  && recentQueries.value.length > 0,
)

/** Recent queries first, then names already in the open result set / settings hits. */
const autoContinueCandidates = computed(() => {
  const out: string[] = []
  const seen = new Set<string>()
  const push = (value: unknown) => {
    const text = String(value ?? '').trim()
    if (!text) return
    const key = text.toLocaleLowerCase()
    if (seen.has(key)) return
    seen.add(key)
    out.push(text)
  }
  for (const recent of recentQueries.value) push(recent)
  for (const group of results.value) {
    for (const item of group.data) push(item.name)
  }
  for (const item of settingsMatches.value) push(item.title)
  for (const item of documentationMatches.value) push(item.title)
  return out
})

const {
  ghostSuffix: searchGhostSuffix,
  tryAcceptKeydown: tryAcceptSearchContinuation,
} = useInlineAutoContinue({
  query,
  candidates: autoContinueCandidates,
  enabled: isSearchMode,
  inputEl: searchInput,
})

const aiNeedsSettings = computed(() =>
  Boolean(aiError.value)
  && /settings|настройк/i.test(aiError.value),
)

const semanticStatusText = computed(() => {
  if (!semanticHealth.value?.searched) return ''
  if (semanticHealth.value.failed) return t('globalSearch.health_failed')
  return semanticEmptyHint.value || t('globalSearch.semanticNoResults')
})

function trackRecentQuery(value: string) {
  recentQueries.value = rememberRecentQuery(value, recentQueries.value)
}

function runRecentQuery(value: string) {
  query.value = value
  selectedIndex.value = -1
  trackRecentQuery(value)
  focusSearchField()
  void search()
}

function openLocalAiSettings() {
  closeThenNavigate(() => {
    void router.push({path: '/settings', query: {tab: 'general', section: 'local_ai'}})
  })
}

function onCommandsFillQuery(value: string) {
  query.value = value
  focusSearchField()
}

const {busy: mixBusy, playAsMix} = useNlMixPlayback({
  t,
  query,
  mediaTypeId: resolveSemanticMediaTypeId,
  onStart: () => { dialog.value = false },
})

const selectedIsTag = computed(() => {
  const row = flatResults.value[selectedIndex.value]
  return Boolean(row && row.kind === 'item' && !row.group.is_media)
})

const canRunSemanticOnEnter = computed(() =>
  !loading.value
  && Boolean(query.value.trim())
  && !results.value.length
  && !settingsMatches.value.length
  && !documentationMatches.value.length
  && !pinnedTags.value.length
  && !semanticHealth.value?.searched,
)

function openInMode(mode: 'search' | 'commands') {
  // The notifications menu has a higher CSS layer than dialogs and must yield focus.
  useNotificationsStore().show = false
  const switching = dialog.value && paletteMode.value !== mode
  paletteMode.value = mode
  dialog.value = true
  if (!switching) {
    query.value = ''
    pinnedTags.value = []
    results.value = []
    semanticHealth.value = null
    aiExplanation.value = ''
    aiError.value = ''
    clearHighlightCache()
    selectedIndex.value = -1
  }
  commandsPanel.value?.resetActive()
  focusSearchField()
  if (mode === 'search') {
    recentQueries.value = loadRecentQueries()
    void refreshSemanticHealth()
    void refreshLocalAiReady()
  }
}

function showSearch() {
  openInMode('search')
}

function showCommands() {
  openInMode('commands')
}

function toggleCommands() {
  if (dialog.value && isCommandsMode.value) {
    dialog.value = false
    return
  }
  showCommands()
}

function setPaletteMode(mode: 'search' | 'commands') {
  if (paletteMode.value === mode) return
  paletteMode.value = mode
  query.value = ''
  pinnedTags.value = []
  results.value = []
  semanticHealth.value = null
  aiExplanation.value = ''
  aiError.value = ''
  clearHighlightCache()
  selectedIndex.value = -1
  commandsPanel.value?.resetActive()
  focusSearchField()
  if (mode === 'search') {
    void refreshSemanticHealth()
    void refreshLocalAiReady()
  }
}

function onModeToggle(mode: unknown) {
  if (mode === 'search' || mode === 'commands') setPaletteMode(mode)
}

async function onCommandRun(command: CommandPaletteCommand) {
  dialog.value = false
  await command.run()
}

useHotkey('slash', () => {
  if (playerStore.active) return
  if (dialog.value && isSearchMode.value) {
    dialog.value = false
    return
  }
  openInMode('search')
})

function isLocalAiStatusReady(status: {
  enabled?: boolean | string | number
  status?: string
}) {
  const enabled = status.enabled === true
    || status.enabled === 1
    || status.enabled === '1'
    || status.enabled === 'true'
  return enabled && ['downloaded', 'loaded'].includes(String(status.status || ''))
}

async function refreshLocalAiReady() {
  try {
    const status = (await typedApi.getLocalAiStatus()).data
    localAiReady.value = isLocalAiStatusReady(status)
  } catch {
    localAiReady.value = false
  }
}

function stripAiPrefix(raw: string): string {
  return String(raw || '').replace(/^(ai|ии)\s*:\s*/i, '').trim()
}

function flashAiCaption(text: string, isError = false) {
  if (aiCaptionTimer != null) {
    clearTimeout(aiCaptionTimer)
    aiCaptionTimer = null
  }
  if (isError) {
    aiError.value = text
    aiExplanation.value = ''
  } else {
    aiExplanation.value = text
    aiError.value = ''
  }
  aiCaptionTimer = setTimeout(() => {
    aiExplanation.value = ''
    aiError.value = ''
    aiCaptionTimer = null
  }, 3500)
}

async function runAiInterpret() {
  const raw = query.value.trim()
  const q = stripAiPrefix(raw)
  if (!q || aiBusy.value) return

  await refreshLocalAiReady()
  if (!localAiReady.value) {
    flashAiCaption(t('globalSearch.ai_not_ready'), true)
    return
  }

  aiBusy.value = true
  aiError.value = ''
  aiExplanation.value = t('globalSearch.ai_loading')
  aiAbortController?.abort()
  aiAbortController = new AbortController()

  try {
    let applied = false
    await typedApi.streamLocalAiChat(
      {
        mode: 'search',
        locale: String(locale.value || 'en'),
        messages: [{role: 'user', content: q}],
        context: {q},
      },
      aiAbortController.signal,
      (event) => {
        if (event.type === 'done') {
          const parsed = event.parsed || null
          const tagIds = Array.isArray(parsed?.tagIds)
            ? parsed.tagIds.map((id) => Number(id)).filter((id) => Number.isFinite(id) && id > 0)
            : []
          const tagNames = Array.isArray(parsed?.tags)
            ? parsed.tags.map((name) => String(name || '').trim()).filter(Boolean)
            : []
          const residual = String(parsed?.query ?? '').trim()
          const explanation = String(parsed?.explanation || '').trim()

          if (!tagIds.length && !residual && !explanation) {
            flashAiCaption(t('globalSearch.ai_failed'), true)
            return
          }

          const nextPins: PinnedSearchTag[] = []
          for (let i = 0; i < tagIds.length; i += 1) {
            const id = tagIds[i]!
            if (nextPins.some((pin) => pin.id === id)) continue
            nextPins.push({
              id,
              name: tagNames[i] || `#${id}`,
              metaId: null,
            })
          }
          // Keep previously pinned tags and append new ones.
          const merged = [...pinnedTags.value]
          for (const pin of nextPins) {
            if (!merged.some((entry) => entry.id === pin.id)) merged.push(pin)
          }
          pinnedTags.value = merged
          query.value = residual
          applied = true
          flashAiCaption(explanation || t('globalSearch.ai_applied'))
          void search()
        }
        if (event.type === 'error') {
          flashAiCaption(event.message || t('globalSearch.ai_failed'), true)
        }
        if (event.type === 'aborted' && !applied) {
          aiExplanation.value = ''
        }
      },
    )
  } catch (error) {
    if ((error as Error)?.name !== 'AbortError') {
      flashAiCaption(t('globalSearch.ai_failed'), true)
    }
  } finally {
    aiBusy.value = false
  }
}

let unregisterShowGlobalSearch: (() => void) | null = null
let unregisterShowCommandPalette: (() => void) | null = null
let unregisterToggleCommandPalette: (() => void) | null = null

onMounted(() => {
  unregisterShowGlobalSearch = registerAppShellHandler('showGlobalSearch', showSearch)
  unregisterShowCommandPalette = registerAppShellHandler('showCommandPalette', showCommands)
  unregisterToggleCommandPalette = registerAppShellHandler('toggleCommandPalette', toggleCommands)
})

onBeforeUnmount(() => {
  unregisterShowGlobalSearch?.()
  unregisterShowGlobalSearch = null
  unregisterShowCommandPalette?.()
  unregisterShowCommandPalette = null
  unregisterToggleCommandPalette?.()
  unregisterToggleCommandPalette = null
  abortController?.abort()
  runSearch.cancel()
})

async function focusSearchField() {
  await nextTick()
  searchInput.value?.focus()
  setTimeout(() => searchInput.value?.focus(), 50)
}

function onInputShellMouseDown(e: MouseEvent) {
  if (e.target === searchInput.value) return
  e.preventDefault()
  focusSearchField()
}

function resetExpandedGroups() {
  expandedGroupIds.value.clear()
  triggerRef(expandedGroupIds)
}

function expandGroup(groupId: string) {
  if (expandedGroupIds.value.has(groupId)) return
  expandedGroupIds.value.add(groupId)
  triggerRef(expandedGroupIds)
}

async function showMoreResults(row: Extract<FlatResultRow, {kind: 'show-more'}>) {
  const {group, hiddenCount} = row
  if (hiddenCount) {
    expandGroup(group.group_id)
    return
  }

  const {mediaTypeId} = group
  const signal = abortController?.signal
  if (mediaTypeId == null || group.nextOffset == null || group.loadingMore || !signal || signal.aborted || loading.value) return

  const q = mediaSearchQuery
  const tagIds = pinnedTags.value.map((tag) => tag.id)
  const seen = new Set(group.data.map((item) => item.id))
  group.loadingMore = true
  try {
    while (group.nextOffset != null) {
      const {data} = await typedApi.searchGlobalMediaPage({
        q, mediaTypeId, offset: group.nextOffset, limit: RESULT_LIMIT, tagIds,
      }, {signal})
      if (signal.aborted || q !== mediaSearchQuery) return

      group.nextOffset = data.nextOffset
      const newItems = normalizeSearchMedia(data.items).filter((item) => !seen.has(item.id))
      if (newItems.length) {
        expandGroup(group.group_id)
        group.data.push(...newItems)
        return
      }
    }
  } catch (error) {
    if (!signal.aborted) console.error(error)
  } finally {
    group.loadingMore = false
  }
}

function resetState() {
  abortController?.abort()
  runSearch.cancel()
  query.value = ''
  pinnedTags.value = []
  results.value = []
  resetExpandedGroups()
  clearHighlightCache()
  loading.value = false
  selectedIndex.value = -1
  paletteMode.value = 'search'
  commandsPanel.value?.resetActive()
}

function closeThenNavigate(action: () => void) {
  hideHoverImage()
  void navigateAfterDialogClose(dialog, action)
}

function onDialogClose() {
  resetState()
}


async function searchSemantic() {
  mediaCorrectedQuery.value = ''
  const q = query.value.trim()
  if (!q) {
    results.value = []
    loading.value = false
    return
  }
  if (!proGate.requirePro('ai_search')) {
    results.value = []
    loading.value = false
    return
  }

  // Abort any in-flight text/semantic request; button stays disabled while loading
  // so double-clicks cannot stack overlapping Find scene runs.
  abortController?.abort()
  abortController = new AbortController()
  const {signal} = abortController
  const generation = ++semanticSearchGeneration.value

  loading.value = true
  results.value = []
  resetExpandedGroups()
  selectedIndex.value = -1
  trackRecentQuery(q)

  try {
    const mediaTypeId = resolveSemanticMediaTypeId()
    const searchRes = await typedApi.semanticSearch({
      query: q,
      mediaTypeId,
      limit: SEMANTIC_RESULT_LIMIT,
      locale: settingsStore.locale || 'en',
    })

    if (signal.aborted) return

    const hits = parseSemanticHits(searchRes.data)
    const {ids, seekableCount} = hits

    semanticHealth.value = {
      modelStatus: String(searchRes.data?.modelStatus || semanticHealth.value?.modelStatus || 'unknown'),
      indexedCount: Number(searchRes.data?.indexedCount ?? semanticHealth.value?.indexedCount ?? 0),
      previewCandidatesCount: Number(
        searchRes.data?.previewCandidatesCount
        ?? semanticHealth.value?.previewCandidatesCount
        ?? 0,
      ),
      missingEmbeddingsCount: Number(
        searchRes.data?.missingEmbeddingsCount
        ?? semanticHealth.value?.missingEmbeddingsCount
        ?? 0,
      ),
      seekableCount,
      searched: true,
      failed: Boolean(searchRes.data?.error),
      translated: Boolean(searchRes.data?.translated),
      searchQuery: String(searchRes.data?.searchQuery || q),
      originalQuery: String(searchRes.data?.originalQuery || q),
    }

    if (searchRes.data?.error) {
      console.error('Semantic search error:', searchRes.data.error)
      return
    }

    if (!ids.length) return

    dialog.value = false
    const scopeLabel = String(
      searchRes.data?.translated
        ? (searchRes.data?.originalQuery || q)
        : (searchRes.data?.searchQuery || q),
    ).trim()

    const basicsRes = await typedApi.getMediaBasics({ids})
    if (signal.aborted) return

    const basicsById = new Map<number, MediaItem>()
    for (const item of Array.isArray(basicsRes.data?.items) ? basicsRes.data.items : []) {
      const id = Number(item?.id)
      if (Number.isFinite(id) && id > 0) basicsById.set(id, item as MediaItem)
    }

    const playlist: MediaItem[] = buildSemanticPlaylist(hits, basicsById, (item) =>
      isVideoMediaType(mediaTypes.value.find((entry) => entry.id === Number(item.mediaTypeId))))

    const showAllMatches = () => {
      void openMediaList({
        mediaTypeId: mediaTypeId ?? undefined,
        ids,
        scope: {
          kind: 'semantic',
          label: scopeLabel || q,
        },
      })
    }

    if (!playlist.length) {
      await openMediaList({
        mediaTypeId: mediaTypeId ?? undefined,
        ids,
        scope: {
          kind: 'semantic',
          label: scopeLabel || q,
        },
      })
      return
    }

    const first = pickFirstSeekableInTopN(playlist, 5).item || playlist[0]
    const seekTime = Number(first.segmentStart)
    const hasSeek = hasUsableSceneSeek(seekTime)
    const queryLabel = scopeLabel || q

    const playMatchingScene = async () => {
      const ok = await itemsStore.playVideo({
        video: first,
        time: hasSeek ? seekTime : 0,
        videos: playlist,
        trustPath: true,
        player: 'builtin',
      })
      // Same file already open: force an explicit seek in the builtin player.
      if (ok && hasSeek && Number(playerStore.media?.id) === Number(first.id)) {
        await nextTick()
        playerStore.playerJumpTo(seekTime)
      }
      return ok
    }

    const markSceneJumpDone = (notificationId?: number) => {
      if (notificationId == null || !hasSeek) return
      useNotificationsStore().updateNotification(notificationId, {
        title: t('globalSearch.scene_play_jumped_title'),
        text: t('globalSearch.scene_play_jumped_query', {
          time: formatNlMixSeekTime(seekTime),
          query: queryLabel,
        }),
        icon: 'check-circle-outline',
      })
    }

    const played = await playMatchingScene()

    const notificationActions = [
      ...(hasSeek
        ? [{
          id: 'jump-to-scene',
          text: t('globalSearch.scene_play_jump', {time: formatNlMixSeekTime(seekTime)}),
          icon: 'skip-forward',
          action: async (notification: {id?: number}) => {
            const ok = await playMatchingScene()
            if (ok) markSceneJumpDone(notification?.id)
          },
          hide: false,
        }]
        : []),
      {
        id: 'show-semantic-matches',
        text: t('globalSearch.scene_play_show_all'),
        icon: 'view-grid-outline',
        action: showAllMatches,
        hide: true,
      },
    ]
    if (!hasSeek || seekableCount <= 0) {
      notificationActions.push({
        id: 'enable-scene-jump',
        text: t('globalSearch.enable_scene_jump'),
        icon: 'image-multiple-outline',
        action: () => { void enableSceneJump() },
        hide: true,
      })
    }

    const notificationId = setNotification({
      type: 'success',
      title: played && hasSeek
        ? t('globalSearch.scene_play_jumped_title')
        : t('globalSearch.scene_play_title'),
      text: hasSeek
        ? (
          played
            ? t('globalSearch.scene_play_jumped_query', {
              time: formatNlMixSeekTime(seekTime),
              query: queryLabel,
            })
            : t('globalSearch.scene_play_text_at_query', {
              time: formatNlMixSeekTime(seekTime),
              query: queryLabel,
            })
        )
        : (
          seekableCount <= 0
            ? t('globalSearch.scene_play_text_no_seek')
            : t('globalSearch.scene_play_text')
        ),
      icon: played && hasSeek ? 'check-circle-outline' : 'play-circle-outline',
      timeout: 12000,
      click: async () => {
        const ok = await playMatchingScene()
        if (ok) markSceneJumpDone(notificationId)
      },
      actions: notificationActions,
    })
  } catch (e: unknown) {
    const err = e as {code?: string; name?: string}
    if (err?.code === 'ERR_CANCELED' || err?.name === 'CanceledError') return
    console.error(e)
    if (generation !== semanticSearchGeneration.value) return
    await refreshSemanticHealth({searched: true, failed: true})
  } finally {
    if (generation === semanticSearchGeneration.value && !signal.aborted) {
      loading.value = false
    }
  }
}


async function loadGroupMatchCounts(q: string, tagIds: number[], signal: AbortSignal) {
  await Promise.all(results.value.map(async (group) => {
    if (group.nextOffset === undefined || group.mediaTypeId == null) return
    try {
      const {data} = await typedApi.searchGlobalMediaPage({
        q, tagIds, mediaTypeId: group.mediaTypeId, offset: 0, limit: RESULT_LIMIT, countOnly: true,
      }, {signal})
      if (!signal.aborted && q === mediaSearchQuery && data.total != null) {
        group.totalMatches = data.total
        if (group.data.length === data.total) group.nextOffset = null
      }
    } catch (error) {
      if (!signal.aborted) console.error(error)
    }
  }))
}

async function search() {
  mediaCorrectedQuery.value = ''
  const q = query.value.trim()
  const tagIds = pinnedTags.value.map((tag) => tag.id)
  if (!q && !tagIds.length) {
    results.value = []
    loading.value = false
    return
  }

  if (!mediaTypes.value.length) {
    loading.value = false
    return
  }

  abortController?.abort()
  abortController = new AbortController()
  const {signal} = abortController

  loading.value = true
  results.value = []
  resetExpandedGroups()

  try {
    const fetchResults = (text: string) => typedApi.searchGlobal(
      {
        q: text,
        limit: RESULT_LIMIT,
        ...(tagIds.length ? {tagIds} : {}),
      },
      {signal},
    )
    const hasResults = (res: Awaited<ReturnType<typeof fetchResults>>) =>
      Boolean(res.data.media?.length || res.data.tags?.length)

    let searchRes = await fetchResults(q)
    let effectiveQuery = q
    if (signal.aborted) return

    // Wrong keyboard layout ("ыац" -> "sfw") or Cyrillic spelling: retry with only the three most likely
    // alternatives, to keep the extra requests bounded.
    if (q && !hasResults(searchRes) && layoutCorrectionEnabled.value) {
      for (const alternative of keyboardLayoutAlternatives(q, locale.value).slice(0, 3)) {
        const altRes = await fetchResults(alternative)
        if (signal.aborted) return
        if (hasResults(altRes)) {
          searchRes = altRes
          effectiveQuery = alternative
          break
        }
      }
    }

    mediaSearchQuery = effectiveQuery
    mediaCorrectedQuery.value = effectiveQuery !== q ? effectiveQuery : ''
    if (effectiveQuery !== cachedHighlightQuery) {
      clearHighlightCache()
      cachedHighlightQuery = effectiveQuery
    }
    if (q) trackRecentQuery(q)

    const mediaGroups = buildMediaGroups(normalizeSearchMedia(searchRes.data.media || []), mediaTypes.value, (type) => getMediaTypeName(type, t))
    for (const group of mediaGroups) group.nextOffset = 0
    const tagGroups = buildTagGroups(normalizeSearchTags(searchRes.data.tags || []), meta.value)
    results.value = sortGroups([...mediaGroups, ...tagGroups], mediaTypes.value, meta.value)
    void loadGroupMatchCounts(effectiveQuery, tagIds, signal)
  } catch (e: unknown) {
    const err = e as { code?: string; name?: string }
    if (err?.code === 'ERR_CANCELED' || err?.name === 'CanceledError') return
    console.error(e)
  } finally {
    if (!signal.aborted) loading.value = false
  }
}

const runSearch = debounce(search, 250)

function onQueryInput() {
  if (isCommandsMode.value) return

  if (semanticHealth.value?.searched) {
    semanticHealth.value = {
      ...semanticHealth.value,
      searched: false,
      failed: false,
    }
  }

  if (!query.value.trim() && !pinnedTags.value.length) {
    abortController?.abort()
    runSearch.cancel()
    results.value = []
    resetExpandedGroups()
    loading.value = false
    selectedIndex.value = -1
    return
  }

  loading.value = true
  selectedIndex.value = -1
  runSearch()
}

function pinSelectedTag() {
  const row = flatResults.value[selectedIndex.value]
  if (!row || row.kind !== 'item' || row.group.is_media) return

  const tag = row.item as GlobalSearchTag
  if (!Number.isFinite(tag.id)) return
  if (pinnedTags.value.some((entry) => entry.id === tag.id)) return

  pinnedTags.value = [
    ...pinnedTags.value,
    {
      id: tag.id,
      name: String(tag.name ?? ''),
      metaId: tag.metaId ?? null,
    },
  ]
  query.value = ''
  runSearch.cancel()
  loading.value = true
  selectedIndex.value = -1
  void search()
  focusSearchField()
}

function unpinTag(tagId: number) {
  pinnedTags.value = pinnedTags.value.filter((tag) => tag.id !== tagId)
  runSearch.cancel()
  if (!query.value.trim() && !pinnedTags.value.length) {
    abortController?.abort()
    results.value = []
    resetExpandedGroups()
    loading.value = false
    selectedIndex.value = -1
    return
  }
  loading.value = true
  selectedIndex.value = -1
  void search()
  focusSearchField()
}

watch(query, (value) => {
  if (!value) onQueryInput()
})

// A query typed before the media types arrive finds no media: search again once they are there.
watch(() => mediaTypes.value.length, (count, previous) => {
  if (count && !previous && dialog.value && isSearchMode.value && hasActiveSearch.value) void search()
})

watch(
  () => playerStore.active || imageViewerStore.active,
  (active) => {
    if (active && dialog.value) dialog.value = false
  },
)

function openGroup(group: SearchGroup) {
  if (group.is_media) openMediaPage(group.mediaTypeId)
  else openMeta(group.metaId)
}

function showMediaInLibrary(media: GlobalSearchMedia, mediaTypeId?: number) {
  const id = Number(media.id)
  const typeId = Number(mediaTypeId || media.mediaTypeId)
  if (!Number.isFinite(id) || id <= 0 || !Number.isFinite(typeId) || typeId <= 0) return
  closeThenNavigate(() => {
    beginLibraryReveal(id, typeId)
    void router.push(`/media?mediaTypeId=${typeId}`)
  })
}

function openMedia(media: GlobalSearchMedia, mediaTypeId?: number) {
  closeThenNavigate(() => {
    const type = mediaTypes.value.find(item => item.id === Number(mediaTypeId || media.mediaTypeId))
    const kind = resolveOpenMediaKind(type, {path: media.path})

    if (kind === 'view-image') {
      itemsStore.viewImage({image: media})
    } else if (kind === 'play-av') {
      itemsStore.playVideo({video: media})
    } else if (kind === 'preview-text' || kind === 'open-path') {
      openTextMedia(media)
    } else if (kind === 'read-comic') {
      openComic(media)
    } else {
      router.push(`/media?mediaTypeId=${mediaTypeId || media.mediaTypeId}`)
    }
  })
}

function openMeta(metaId?: number) {
  closeThenNavigate(() => {
    router.push(`/meta?metaId=${metaId}`)
  })
}

function openMediaPage(mediaTypeId?: number) {
  closeThenNavigate(() => {
    router.push(`/media?mediaTypeId=${mediaTypeId}`)
  })
}

function openTag(tag: Tag) {
  closeThenNavigate(() => {
    router.push(`/tag?metaId=${tag.metaId}&tagId=${tag.id}&mediaTypeId=${getDefaultMediaTypeId(mediaTypes.value)}`)
  })
}

function openSetting(item: SettingsSearchItem) {
  closeThenNavigate(() => { void router.push({path: '/settings', query: {tab: item.tab, section: item.section}}) })
}

function openDocumentation(item: SettingsSearchItem) {
  closeThenNavigate(() => appShell.showDocumentation(item.section))
}

function openNavigationResult(row: Extract<FlatResultRow, {kind: 'setting' | 'documentation'}>) {
  if (row.kind === 'documentation') openDocumentation(row.item)
  else openSetting(row.item)
}

function settingContext(item: SettingsSearchItem) {
  return settingsMatchContext(item, navigationQuery.value)
}

function openFirstResult() {
  const row = flatResults.value.find(entry => entry.kind === 'item' || entry.kind === 'setting' || entry.kind === 'documentation')
  if (!row) return

  if (row.kind === 'setting' || row.kind === 'documentation') { openNavigationResult(row); return }
  if (row.group.is_media) openMedia(row.item as GlobalSearchMedia, row.group.mediaTypeId)
  else openTag(row.item as Tag)
}

function openSelectedResult() {
  const row = flatResults.value[selectedIndex.value]
  if (!row || row.kind === 'header' || row.kind === 'section') {
    openFirstResult()
    return
  }

  if (row.kind === 'show-more') {
    void showMoreResults(row)
    return
  }

  if (row.kind === 'setting' || row.kind === 'documentation') { openNavigationResult(row); return }
  if (row.group.is_media) openMedia(row.item as GlobalSearchMedia, row.group.mediaTypeId)
  else openTag(row.item as Tag)
}

function scrollSelectedIntoView() {
  nextTick(() => {
    if (selectedIndex.value >= 0) {
      resultsScroller.value?.scrollToIndex(selectedIndex.value)
    }
  })
}

function moveSelection(direction: number) {
  const indices = navigableIndices.value
  if (!indices.length) return

  if (selectedIndex.value === -1) {
    selectedIndex.value = direction > 0 ? indices[0] : indices[indices.length - 1]
  } else {
    const pos = indices.indexOf(selectedIndex.value)
    const nextPos = (pos === -1 ? 0 : pos) + direction

    if (nextPos >= 0 && nextPos < indices.length) {
      selectedIndex.value = indices[nextPos]
    }
  }

  scrollSelectedIntoView()
}

function clearAllSearch() {
  query.value = ''
  pinnedTags.value = []
  abortController?.abort()
  aiAbortController?.abort()
  aiBusy.value = false
  aiExplanation.value = ''
  aiError.value = ''
  runSearch.cancel()
  results.value = []
  resetExpandedGroups()
  clearHighlightCache()
  loading.value = false
  selectedIndex.value = -1
  focusSearchField()
}

function onSearchKeydown(e: KeyboardEvent) {
  if (isCommandsMode.value) {
    if (e.key === 'ArrowDown') {
      e.preventDefault()
      commandsPanel.value?.moveActive(1)
      return
    }
    if (e.key === 'ArrowUp') {
      e.preventDefault()
      commandsPanel.value?.moveActive(-1)
      return
    }
    if (e.key === 'Enter') {
      e.preventDefault()
      void commandsPanel.value?.runActive()
      return
    }
    if (e.key === 'Tab') {
      e.preventDefault()
      setPaletteMode('search')
      return
    }
    return
  }

  // Shift+Tab always switches to commands, even while a ghost suggestion is visible.
  if (e.key === 'Tab' && e.shiftKey) {
    e.preventDefault()
    setPaletteMode('commands')
    return
  }

  if (tryAcceptSearchContinuation(e)) {
    onQueryInput()
    return
  }

  if (e.key === 'Escape' && aiBusy.value) {
    e.preventDefault()
    e.stopPropagation()
    aiAbortController?.abort()
    aiBusy.value = false
    aiExplanation.value = ''
    return
  }
  if (e.key === 'ArrowDown') {
    e.preventDefault()
    moveSelection(1)
  } else if (e.key === 'ArrowUp') {
    e.preventDefault()
    moveSelection(-1)
  } else if (e.key === 'Enter') {
    e.preventDefault()
    // Explicit AI prefix: interpret then search (does not use debounce).
    if (/^(ai|ии)\s*:/i.test(query.value.trim())) {
      void runAiInterpret()
      return
    }
    // ⌘/Ctrl+Enter always runs semantic search.
    if (e.metaKey || e.ctrlKey) {
      void searchSemantic()
      return
    }
    // Shift+Enter plays a hybrid NL mix (filters + CLIP).
    if (e.shiftKey && query.value.trim()) {
      void playAsMix()
      return
    }
    // No text hits — Enter runs semantic search on the query.
    if (
      !loading.value
      && query.value.trim()
      && !results.value.length
      && !settingsMatches.value.length
      && !documentationMatches.value.length
      && !pinnedTags.value.length
    ) {
      void searchSemantic()
      return
    }
    openSelectedResult()
  } else if (e.key === 'Tab') {
    e.preventDefault()
    // Tab accepts ghost above. Otherwise: pin selected tag, or switch to commands.
    if (selectedIsTag.value) {
      pinSelectedTag()
      return
    }
    setPaletteMode('commands')
  } else if (e.key === 'Backspace' && !query.value && pinnedTags.value.length) {
    e.preventDefault()
    unpinTag(pinnedTags.value[pinnedTags.value.length - 1].id)
  }
}

function onItemMouseenter(row: FlatResultRow, index: number) {
  if (row.kind === 'header' || row.kind === 'section') return
  selectedIndex.value = index
}

let contextMenuRequestId = 0

async function showResultContextMenu(event: MouseEvent, row: FlatResultRow, index: number) {
  event.preventDefault()
  event.stopPropagation()
  hideHoverImage()

  if (row.kind !== 'item') return
  // Tag results show the tag's card next to the menu; read the row before the awaits below.
  const tagCard = row.group.is_media ? {} : tagCardMenuFields(event, row.item as GlobalSearchTag)
  const anchorRect = anchorRectFromEvent(event)

  selectedIndex.value = index

  const requestId = ++contextMenuRequestId
  const isMedia = row.group.is_media
  const item = isMedia
    ? {
        ...row.item,
        mediaTypeId: (row.item as GlobalSearchMedia).mediaTypeId ?? row.group.mediaTypeId,
      } as GlobalSearchMedia
    : row.item
  let fileExists = true

  if (isMedia) {
    const mediaPath = String((item as GlobalSearchMedia).path ?? '')
    if (mediaPath) {
      fileExists = await checkFileExists(mediaPath)
      if (requestId !== contextMenuRequestId) return
    }
  }

  const tagMeta: Meta | null | undefined = isMedia
    ? null
    : meta.value.find((entry) => entry.id === Number((item as GlobalSearchTag).metaId)) ?? null

  const {getContextMenu} = useItemContextMenu(
    item,
    isMedia ? 'media' : 'tag',
    tagMeta,
    fileExists,
    null,
    {singleItem: true},
  )

  const mediaMenu = getContextMenu() as ContextMenuEntry[]
  contextMenuStore.showContextMenu({
    content: isMedia
      ? [{
        type: 'item',
        name: t('globalSearch.show_in_library'),
        icon: 'image-filter-center-focus',
        action: () => showMediaInLibrary(item as GlobalSearchMedia, row.group.mediaTypeId),
      }, {type: 'divider'}, ...mediaMenu]
      : mediaMenu,
    x: event.clientX,
    y: event.clientY,
    tagMeta,
    targetItemId: Number(item.id) || null,
    ...tagCard,
    ...(isMedia ? {detailMedia: item as MediaItem, anchorRect} : {}),
  })
}

function showResultHover(event: MouseEvent, row: FlatResultRow) {
  if (row.kind !== 'item') return
  if (row.group.is_media) {
    const type = mediaTypes.value.find(item => item.id === row.group.mediaTypeId)
    showHoverImage(event, row.group.mediaTypeId ?? null, row.item.id, 'media', {
      width: row.item.width as number | undefined,
      height: row.item.height as number | undefined,
      isVideo: isVideoMediaType(type),
      label: String(row.item.name ?? ''),
    })
    return
  }

  const tagMetaId = (row.item.metaId as number) ?? null
  const tagMeta = tagMetaId
    ? app.meta.find((item) => item.id === tagMetaId)
    : undefined

  showHoverImage(event, tagMetaId, row.item.id, 'tag', {
    label: String(row.item.name ?? ''),
    imageAspectRatio: tagMeta?.imageAspectRatio,
  })
}

/** Matched-tag chips of a result row; empty for tag rows and for media without matched tags. */
function rowMatchedTags(row: {item: GlobalSearchMedia | GlobalSearchTag; group: {is_media?: boolean}}): MatchedSearchTag[] {
  return getMatchedTags(row.item, Boolean(row.group.is_media))
}

function openMatchedTag(tag: MatchedSearchTag) {
  openTag({
    id: tag.id,
    name: tag.name,
    metaId: tag.metaId ?? undefined,
  } as Tag)
}

function getMatchedTagChipLabel(tag: MatchedSearchTag): string {
  return matchedTagChipLabel(tag, cachedHighlightQuery)
}

function getNameHighlighted(text: string) {
  if (!text) return ''

  let cached = highlightCache.get(text)
  if (cached === undefined) {
    cached = highlightGlobalSearchText(text, cachedHighlightQuery)
    cacheHighlight(text, cached)
  }

  return cached
}
</script>

<template>
  <v-dialog
    v-model="dialog"
    max-width="936"
    class="global-search-dialog"
    @after-leave="onDialogClose"
  >
    <template #activator="{ props: activatorProps }">
      <AppBarButton
        v-bind="activatorProps"
        :action="showSearch"
        :text="t('appbar.buttons.search')"
        icon="magnify"
        hotkey="slash"
        :tooltip-location="tooltipLocation"
      />
    </template>

    <v-card class="global-search" rounded="xl">
      <div class="global-search__header pa-4 pb-3">
        <div class="d-flex align-center justify-space-between mb-3 flex-wrap ga-2">
          <div class="d-flex align-center ga-3 min-w-0">
            <div class="text-h6 text-truncate">{{ headerTitle }}</div>
            <v-chip
              v-if="isSearchMode && hasActiveSearch && !loading && totalResults > 0"
              size="small"
              variant="tonal"
              color="primary"
              class="flex-shrink-0"
            >
              {{ totalResults }}
            </v-chip>
          </div>
          <div class="d-flex align-center ga-2 flex-shrink-0">
            <SettingsSegmentedControl
              :model-value="paletteMode"
              class="global-search__mode-toggle"
              @update:model-value="onModeToggle"
              :label="t('globalSearch.modeSearch')"
              :items="[
                {value: 'search', title: t('globalSearch.modeSearch'), icon: 'mdi-magnify'},
                {value: 'commands', title: t('globalSearch.modeCommands'), icon: 'mdi-console-line'},
              ]"
              compact
            />
            <v-hotkey :keys="isCommandsMode ? 'meta+k' : 'slash'" variant="flat" class="global-search__key-hints"/>
          </div>
        </div>

        <div
          class="global-search__input"
          :class="{'global-search__input--focused': inputFocused}"
          @mousedown="onInputShellMouseDown"
        >
          <v-icon class="global-search__input-icon text-medium-emphasis" size="20">
            {{ isCommandsMode ? 'mdi-console-line' : 'mdi-magnify' }}
          </v-icon>

          <div class="global-search__input-body">
            <v-chip
              v-for="tag in pinnedTags"
              :key="tag.id"
              size="small"
              variant="tonal"
              color="primary"
              closable
              prepend-icon="mdi-tag"
              class="global-search__input-chip"
              @mousedown.stop
              @click:close="unpinTag(tag.id)"
            >
              {{ tag.name }}
            </v-chip>

            <div class="global-search__input-field">
              <span
                v-if="searchGhostSuffix"
                class="global-search__input-ghost"
                aria-hidden="true"
              >
                <span class="global-search__input-ghost-pad">{{ query }}</span><span class="global-search__input-ghost-suffix">{{ searchGhostSuffix }}</span>
              </span>
              <input
                ref="searchInput"
                v-model="query"
                class="global-search__input-text"
                type="text"
                autocomplete="off"
                spellcheck="false"
                :placeholder="inputPlaceholder"
                @input="onQueryInput"
                @keydown="onSearchKeydown"
                @focus="inputFocused = true"
                @blur="inputFocused = false"
              >
            </div>
          </div>

          <div class="global-search__tools">
            <v-btn
              v-if="isSearchMode"
              :class="{'global-search__reserved': !query.trim()}"
              class="global-search__input-semantic"
              variant="tonal"
              color="primary"
              density="compact"
              size="small"
              rounded="pill"
              tabindex="-1"
              prepend-icon="mdi-brain"
              :loading="loading"
              :disabled="loading"
              @mousedown.prevent
              @click.stop="searchSemantic"
            >
              {{ t('globalSearch.findScene') }}
              <v-tooltip activator="parent" location="top">
                {{ t('globalSearch.findSceneTip') }}
              </v-tooltip>
            </v-btn>

            <v-btn
              :aria-label="t('globalSearch.ai_tip')"
              v-if="isSearchMode && (localAiReady || aiBusy)"
              class="global-search__input-ai"
              icon
              variant="text"
              density="compact"
              size="small"
              :loading="aiBusy"
              :disabled="aiBusy || !query.trim()"
              tabindex="-1"
              @mousedown.prevent
              @click.stop="runAiInterpret"
            >
              <v-icon size="18">mdi-creation-outline</v-icon>
              <v-tooltip activator="parent" location="top">
                {{ t('globalSearch.ai_tip') }}
              </v-tooltip>
            </v-btn>

            <v-btn
              :aria-label="t('globalSearch.play_mix')"
              v-if="isSearchMode"
              :class="{'global-search__reserved': !query.trim()}"
              class="global-search__input-mix"
              icon
              variant="text"
              density="compact"
              size="small"
              :loading="mixBusy"
              :disabled="mixBusy"
              tabindex="-1"
              @mousedown.prevent
              @click.stop="playAsMix"
            >
              <v-icon size="18">mdi-playlist-music</v-icon>
              <v-tooltip activator="parent" location="top">
                {{ t('globalSearch.play_mix') }}
              </v-tooltip>
            </v-btn>
          </div>

          <v-btn
            :aria-label="t('browser_layout.clear_search')"
            :class="{'global-search__reserved': !query && !pinnedTags.length}"
            class="global-search__input-clear"
            icon
            variant="text"
            density="compact"
            size="small"
            tabindex="-1"
            @mousedown.prevent
            @click.stop="clearAllSearch"
          >
            <v-icon size="18">mdi-close</v-icon>
          </v-btn>
        </div>

        <div
          v-if="isSearchMode && (aiExplanation || aiError)"
          class="global-search__ai-caption text-caption px-1 pt-2"
          :class="aiError ? 'text-error' : 'text-medium-emphasis'"
        >
          <span>{{ aiError || aiExplanation }}</span>
          <v-btn
            v-if="aiNeedsSettings"
            class="ml-2"
            size="x-small"
            variant="text"
            color="primary"
            @click="openLocalAiSettings"
          >
            {{ t('globalSearch.ai_open_settings') }}
          </v-btn>
        </div>
      </div>

      <v-divider/>

      <GlobalSearchCommands
        v-if="isCommandsMode"
        ref="commandsPanel"
        :query="query"
        @run="onCommandRun"
        @open-layout-settings="openLayoutCorrectionSettings"
        @fill-query="onCommandsFillQuery"
      />

      <v-card-text v-else class="global-search__body pa-0">
        <v-progress-linear
          v-if="loading"
          color="primary"
          indeterminate
          height="2"
        />

        <GlobalSearchLayoutNotice
          v-if="!loading && layoutCorrectedQueries.length"
          :queries="layoutCorrectedQueries"
          @open-settings="openLayoutCorrectionSettings"
        />

        <div
          v-if="!loading && (!hasActiveSearch || !flatResults.length)"
          class="global-search__status text-center text-medium-emphasis py-6 px-4"
        >
          <v-icon
            class="mb-2"
            size="32"
            color="medium-emphasis"
          >
            {{
              semanticHealth?.searched
                ? 'mdi-brain'
                : (hasActiveSearch ? 'mdi-file-search-outline' : 'mdi-text-search')
            }}
          </v-icon>
          <div class="text-caption mb-3">
            <template v-if="semanticHealth?.searched">
              {{ semanticStatusText }}
            </template>
            <template v-else>
              {{
                hasActiveSearch
                  ? t('globalSearch.noResult')
                  : t('globalSearch.startTypingUnified')
              }}
            </template>
          </div>
          <div
            v-if="semanticTranslatedCaption"
            class="text-caption text-medium-emphasis mb-3"
          >
            {{ semanticTranslatedCaption }}
          </div>

          <div
            v-if="semanticHealth?.searched && showSemanticClipSettingsCta"
            class="mb-3"
          >
            <v-btn
              size="small"
              color="primary"
              variant="tonal"
              prepend-icon="mdi-cog-outline"
              @click="openSemanticSettings"
            >
              {{ t('globalSearch.open_semantic_settings') }}
            </v-btn>
          </div>

          <div
            v-if="showRecentQueries"
            class="global-search__examples mb-3"
          >
            <div class="text-caption text-medium-emphasis mb-2">
              {{ t('globalSearch.recent_label') }}
            </div>
            <div class="global-search__examples-row">
              <v-chip
                v-for="recent in recentQueries"
                :key="recent"
                size="small"
                variant="tonal"
                class="global-search__example-chip"
                prepend-icon="mdi-history"
                @click="runRecentQuery(recent)"
              >
                {{ recent }}
              </v-chip>
            </div>
          </div>

          <div
            v-if="showSemanticExamples"
            class="global-search__examples mb-3"
          >
            <div class="text-caption text-medium-emphasis mb-2">
              {{ t('globalSearch.examples_label') }}
            </div>
            <div class="global-search__examples-row">
              <v-chip
                v-for="example in semanticExamples"
                :key="example"
                size="small"
                variant="tonal"
                color="primary"
                class="global-search__example-chip"
                prepend-icon="mdi-brain"
                @click="runSemanticExample(example)"
              >
                {{ example }}
              </v-chip>
            </div>
          </div>

          <div
            v-if="query.trim() && !semanticHealth?.searched"
            class="mb-3 d-flex flex-wrap justify-center ga-2"
          >
            <v-btn
              size="small"
              color="primary"
              variant="tonal"
              prepend-icon="mdi-brain"
              :loading="loading"
              :disabled="loading"
              @click="searchSemantic"
            >
              {{ t('globalSearch.findScene') }}
            </v-btn>
            <v-btn
              size="small"
              color="primary"
              variant="flat"
              prepend-icon="mdi-playlist-music"
              :loading="mixBusy"
              :disabled="mixBusy || loading"
              @click="playAsMix"
            >
              {{ t('globalSearch.play_mix') }}
            </v-btn>
          </div>

          <div
            v-if="showVisualSetupHintRestore"
            class="global-search__health-restore text-center mt-2"
          >
            <v-btn
              size="x-small"
              variant="text"
              color="primary"
              prepend-icon="mdi-brain"
              @click="restoreVisualSetupHint"
            >
              {{ t('globalSearch.health_setup_show') }}
            </v-btn>
          </div>

          <div
            v-if="showSemanticHealthPanel"
            class="global-search__health text-left mx-auto"
          >
            <div
              v-if="!semanticHealth?.searched"
              class="global-search__health-title-row"
            >
              <button
                type="button"
                class="global-search__health-title global-search__health-toggle text-caption font-weight-medium"
                :aria-expanded="healthDetailsOpen"
                @click="healthDetailsOpen = !healthDetailsOpen"
              >
                <v-icon size="16">{{ healthDetailsOpen ? 'mdi-chevron-down' : 'mdi-chevron-right' }}</v-icon>
                {{ t('globalSearch.health_setup_title') }}
              </button>
              <v-btn
                class="global-search__health-dismiss"
                icon
                variant="text"
                density="compact"
                size="x-small"
                tabindex="-1"
                :aria-label="t('globalSearch.health_setup_dismiss')"
                @click="dismissVisualSetupHint"
              >
                <v-icon size="16">mdi-close</v-icon>
                <v-tooltip activator="parent" location="top">
                  {{ t('globalSearch.health_setup_dismiss') }}
                </v-tooltip>
              </v-btn>
            </div>
            <div v-if="showHealthDetails" class="global-search__health-list">
              <div
                v-for="item in semanticChecklist"
                :key="item.id"
                class="global-search__health-row"
              >
                <v-icon
                  size="14"
                  :color="item.ok ? 'success' : 'warning'"
                >
                  {{ item.ok ? 'mdi-check-circle' : 'mdi-alert-circle-outline' }}
                </v-icon>
                <span class="text-caption">{{ item.text }}</span>
              </div>
            </div>
            <div
              v-if="showHealthDetails && (showSemanticClipSettingsCta || !semanticHasIndex || !semanticModelReady || !semanticHasPreviews || semanticPendingCount > 0)"
              class="global-search__health-actions"
            >
              <v-btn
                size="x-small"
                color="primary"
                variant="flat"
                :loading="healthFix.state.value.running"
                :disabled="healthFix.state.value.running"
                @click="setupVisualSearchQuick"
              >
                {{ t('globalSearch.setup_visual_search_quick', {count: visualSearchQuickSampleSize}) }}
              </v-btn>
              <v-btn
                size="x-small"
                color="primary"
                variant="tonal"
                :loading="healthFix.state.value.running"
                :disabled="healthFix.state.value.running"
                @click="setupVisualSearchFull"
              >
                {{ t('globalSearch.setup_visual_search_full') }}
              </v-btn>
              <v-btn
                size="x-small"
                variant="text"
                @click="openSemanticSettings"
              >
                {{ t('globalSearch.open_semantic_settings') }}
              </v-btn>
            </div>
          </div>
        </div>

        <v-virtual-scroll
          v-if="flatResults.length"
          ref="resultsScroller"
          :items="flatResults"
          :item-height="ROW_HEIGHT"
          :height="resultsScrollHeight"
          :bench="10"
          item-key="id"
          class="virtual-scroller global-search__results"
        >
          <template #default="{ item: row, index }">
            <div
              v-if="row.kind === 'section'"
              class="global-search__section"
              :class="`global-search__section--${row.section}`"
              @mouseenter="selectedIndex = -1"
            >
              <div class="global-search__category">
                <v-icon
                  size="16"
                  class="global-search__category-icon"
                >
                  {{ row.section === 'documentation' ? 'mdi-book-open-page-variant-outline' : row.section === 'settings' ? 'mdi-cog-outline' : row.section === 'tags' ? 'mdi-tag-multiple-outline' : 'mdi-filter-outline' }}
                </v-icon>
                <span class="global-search__category-title">{{ row.title }}</span>
              </div>
            </div>

            <div v-else-if="row.kind === 'setting' || row.kind === 'documentation'"
              class="global-search__item d-flex align-center px-3 text-caption"
              :class="[row.kind === 'documentation' ? 'global-search__documentation' : 'global-search__setting', {'global-search__item--active': index === selectedIndex}]"
              :title="settingContext(row.item)" role="button" tabindex="0"
              @mouseenter="onItemMouseenter(row, index)" @click="openNavigationResult(row)"
              @keydown.enter.prevent="openNavigationResult(row)">
              <v-icon size="16" class="mr-2" color="primary">{{ row.kind === 'documentation' ? 'mdi-book-open-page-variant-outline' : 'mdi-cog-outline' }}</v-icon>
              <span class="global-search__setting-copy">
                <template v-for="(part, i) in highlightSettingsMatch(row.item.title, navigationQuery)" :key="`t-${i}`"><mark v-if="part.matched">{{ part.text }}</mark><template v-else>{{ part.text }}</template></template>
                <span class="text-medium-emphasis"> · <template v-for="(part, i) in highlightSettingsMatch(row.item.category, navigationQuery)" :key="`c-${i}`"><mark v-if="part.matched">{{ part.text }}</mark><template v-else>{{ part.text }}</template></template></span>
                <span v-if="settingContext(row.item)" class="text-medium-emphasis"> · <template v-for="(part, i) in highlightSettingsMatch(settingContext(row.item), navigationQuery)" :key="`h-${i}`"><mark v-if="part.matched">{{ part.text }}</mark><template v-else>{{ part.text }}</template></template></span>
              </span>
              <v-icon size="14" class="ml-2">mdi-arrow-top-right</v-icon>
            </div>

            <div
              v-else-if="row.kind === 'header'"
              class="global-search__group-header"
              @mouseenter="selectedIndex = -1"
              @click="openGroup(row.group)"
            >
              <div class="global-search__category global-search__category--clickable">
                <v-icon
                  size="16"
                  class="global-search__category-icon"
                >
                  mdi-{{ row.group.icon }}
                </v-icon>
                <span class="global-search__category-title">{{ row.group.name }}</span>
                <v-chip
                  class="ml-2"
                  size="x-small"
                  variant="tonal"
                  color="primary"
                >
                  {{ visibleGroupCount(row.group) }}<template v-if="row.group.nextOffset !== undefined && row.group.totalMatches !== visibleGroupCount(row.group)"> / {{ row.group.totalMatches ?? '…' }}</template>
                  <template v-else-if="!row.group.is_media && visibleGroupCount(row.group) < row.group.data.length"> / {{ row.group.data.length }}</template>
                </v-chip>
                <v-spacer/>
                <v-icon
                  size="14"
                  class="text-medium-emphasis"
                >
                  mdi-chevron-right
                </v-icon>
              </div>
            </div>

            <div
              v-else-if="row.kind === 'show-more'"
              class="global-search__show-more d-flex align-center px-3 text-caption"
              :class="{'global-search__item--active': index === selectedIndex}"
              @mouseenter="onItemMouseenter(row, index)"
              @click.stop="showMoreResults(row)"
            >
              <v-icon size="14" class="text-medium-emphasis mr-2">mdi-dots-horizontal</v-icon>
              <v-progress-circular v-if="row.group.loadingMore" indeterminate size="14" width="2"/>
              <span v-else>{{ t('globalSearch.loadMoreMatches') }}</span>
            </div>

            <div
              v-else
              class="global-search__item d-flex align-center px-3 text-caption"
              :class="{'global-search__item--active': index === selectedIndex}"
              @mouseenter="onItemMouseenter(row, index); showResultHover($event, row)"
              @mouseleave.stop="hideHoverImage"
              @contextmenu="showResultContextMenu($event, row, index)"
              @click="row.group.is_media
                ? openMedia(row.item as GlobalSearchMedia, row.group.mediaTypeId)
                : openTag(row.item as Tag)"
            >
              <v-icon size="14" class="text-medium-emphasis mr-2">
                mdi-{{ row.group.is_media ? 'file-outline' : 'tag-outline' }}
              </v-icon>

              <div class="global-search__item-title">
                <span v-if="rowMatchedTags(row).length">{{ row.item.name }}</span>
                <span v-else v-html="getNameHighlighted(row.item.name ?? '')"/>
                <span
                  v-if="shouldShowMatchedSynonyms(row.item, row.group.is_media)"
                  class="global-search__synonyms text-medium-emphasis ml-1"
                >
                  <span class="global-search__synonyms-label">{{ t('globalSearch.viaSynonym') }}</span>
                  <span v-html="getNameHighlighted(getMatchedSynonymsText(row.item as GlobalSearchTag))"/>
                </span>
                <span
                  v-if="shouldShowMatchedBookmark(row.item)"
                  class="global-search__synonyms text-medium-emphasis ml-1"
                >
                  <span class="global-search__synonyms-label">{{ t('globalSearch.viaBookmark') }}</span>
                  <span v-html="getNameHighlighted(getMatchedBookmarkText(row.item))"/>
                </span>
                <span
                  v-if="shouldShowMatchedContent(row.item)"
                  class="global-search__synonyms text-medium-emphasis ml-1"
                >
                  <span class="global-search__synonyms-label">{{ t('globalSearch.viaContent') }}</span>
                  <span v-html="getNameHighlighted(getMatchedContentText(row.item))"/>
                </span>
              </div>

              <v-btn
                v-if="row.group.is_media"
                class="global-search__reveal ml-1"
                :title="t('globalSearch.show_in_library')"
                @keydown.enter.stop
                icon
                size="x-small"
                variant="text"
                :aria-label="t('globalSearch.show_in_library')"
                @click.stop="showMediaInLibrary(row.item as GlobalSearchMedia, row.group.mediaTypeId)"
              >
                <v-icon size="16">mdi-image-filter-center-focus</v-icon>
              </v-btn>

              <div
                v-if="rowMatchedTags(row).length"
                class="global-search__matched-tags ml-2"
              >
                <v-chip
                  size="x-small"
                  variant="tonal"
                  color="primary"
                  prepend-icon="mdi-tag-outline"
                  class="global-search__matched-tag"
                  @click.stop="openMatchedTag(rowMatchedTags(row)[0])"
                >
                  <span v-html="getNameHighlighted(getMatchedTagChipLabel(rowMatchedTags(row)[0]))"/>
                </v-chip>
                <v-chip
                  v-if="rowMatchedTags(row).length > 1"
                  size="x-small"
                  variant="text"
                  class="global-search__matched-tag-more px-1"
                >
                  +{{ rowMatchedTags(row).length - 1 }}
                </v-chip>
              </div>
            </div>
          </template>
        </v-virtual-scroll>
      </v-card-text>

      <v-divider class="global-search__key-hints"/>

      <v-card-actions class="global-search__footer global-search__key-hints px-4 py-2 text-caption text-medium-emphasis">
        <template v-if="isCommandsMode">
          <v-hotkey keys="esc" variant="flat"/>
          <span class="ml-1">{{ t('commandPalette.footer_close') }}</span>
          <v-spacer/>
          <span class="d-inline-flex align-center ga-1">
            <v-hotkey keys="up" variant="flat"/>
            <v-hotkey keys="down" variant="flat"/>
          </span>
          <span class="ml-1">{{ t('commandPalette.footer_nav') }}</span>
          <v-spacer/>
          <v-hotkey keys="enter" variant="flat"/>
          <span class="ml-1">{{ t('commandPalette.footer_run') }}</span>
          <v-spacer/>
          <v-hotkey keys="tab" variant="flat"/>
          <span class="ml-1">{{ t('globalSearch.hintSwitchSearch') }}</span>
        </template>
        <template v-else>
          <v-hotkey keys="esc" variant="flat"/>
          <span class="ml-1">{{ t('globalSearch.hintEsc') }}</span>
          <v-spacer/>
          <span class="d-inline-flex align-center ga-1">
            <v-hotkey keys="up" variant="flat"/>
            <v-hotkey keys="down" variant="flat"/>
          </span>
          <span class="ml-1">{{ t('globalSearch.hintArrows') }}</span>
          <v-spacer/>
          <v-hotkey keys="enter" variant="flat"/>
          <span class="ml-1">{{
            canRunSemanticOnEnter
              ? t('globalSearch.hintEnterSemantic')
              : t('globalSearch.hintEnter')
          }}</span>
          <template v-if="searchGhostSuffix">
            <v-spacer/>
            <v-hotkey keys="tab" variant="flat"/>
            <span class="ml-1">{{ t('globalSearch.hintTab') }}</span>
            <v-spacer/>
            <v-hotkey keys="shift+tab" variant="flat"/>
            <span class="ml-1">{{ t('globalSearch.hintSwitchCommands') }}</span>
          </template>
          <template v-else-if="selectedIsTag">
            <v-spacer/>
            <v-hotkey keys="tab" variant="flat"/>
            <span class="ml-1">{{ t('globalSearch.hintTabPin') }}</span>
            <v-spacer/>
            <v-hotkey keys="shift+tab" variant="flat"/>
            <span class="ml-1">{{ t('globalSearch.hintSwitchCommands') }}</span>
          </template>
          <template v-else-if="query.trim() && !canRunSemanticOnEnter">
            <v-spacer/>
            <v-hotkey keys="meta+enter" variant="flat"/>
            <span class="ml-1">{{ t('globalSearch.hintEnterSemantic') }}</span>
            <v-spacer/>
            <v-hotkey keys="shift+enter" variant="flat"/>
            <span class="ml-1">{{ t('globalSearch.hintPlayMix') }}</span>
            <v-spacer/>
            <v-hotkey keys="tab" variant="flat"/>
            <span class="ml-1">{{ t('globalSearch.hintSwitchCommands') }}</span>
          </template>
          <template v-else-if="canRunSemanticOnEnter">
            <v-spacer/>
            <v-hotkey keys="shift+enter" variant="flat"/>
            <span class="ml-1">{{ t('globalSearch.hintPlayMix') }}</span>
            <v-spacer/>
            <v-hotkey keys="tab" variant="flat"/>
            <span class="ml-1">{{ t('globalSearch.hintSwitchCommands') }}</span>
          </template>
          <template v-else>
            <v-spacer/>
            <v-hotkey keys="tab" variant="flat"/>
            <span class="ml-1">{{ t('globalSearch.hintSwitchCommands') }}</span>
          </template>
        </template>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<style scoped>
.global-search__header {
  position: sticky;
  top: 0;
  z-index: 2;
  background:
    linear-gradient(135deg, rgba(var(--v-theme-primary), 0.14), transparent 75%),
    rgb(var(--v-theme-surface));
}

.global-search__mode-toggle {
  flex: 0 0 auto;
}

.global-search__health {
  max-width: 420px;
  padding: 8px 10px;
  border-radius: 10px;
  background: rgba(var(--v-theme-on-surface), 0.04);
}

.global-search__health-title {
  margin-bottom: 4px;
  line-height: 1.25;
}

.global-search__health-toggle {
  display: flex;
  align-items: center;
  gap: 4px;
  text-align: start;
  cursor: pointer;
}

.global-search__health-title-row {
  display: flex;
  align-items: flex-start;
  gap: 4px;
  margin-bottom: 4px;
}

.global-search__health-title-row .global-search__health-title {
  flex: 1 1 auto;
  margin-bottom: 0;
  min-width: 0;
}

.global-search__health-dismiss {
  flex: 0 0 auto;
  margin-top: -2px;
  margin-right: -4px;
  opacity: 0.65;
}

.global-search__health-dismiss:hover {
  opacity: 1;
}

.global-search__health-restore {
  margin-inline: auto;
}

.global-search__health-list {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.global-search__health-row {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  line-height: 1.25;
}

.global-search__health-row .v-icon {
  flex: 0 0 auto;
  margin-top: 1px;
}

.global-search__health-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px;
  margin-top: 6px;
}

.global-search__input-semantic {
  border-radius: 999px !important;
  flex: 0 0 auto;
  height: 30px !important;
}

.global-search__examples {
  max-width: 440px;
  margin-inline: auto;
}

.global-search__examples-row {
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: 6px;
}

.global-search__example-chip {
  max-width: 100%;
}

.global-search__input {
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 40px;
  padding: 4px 8px 4px 12px;
  border: 1px solid rgba(var(--v-border-color), var(--v-border-opacity));
  border-radius: 999px;
  background: transparent;
  transition: border-color 0.15s ease, box-shadow 0.15s ease;
  cursor: text;
}

.global-search__input--focused {
  border-color: rgb(var(--v-theme-primary));
  box-shadow: 0 0 0 1px rgb(var(--v-theme-primary));
}

.global-search__input-icon {
  flex: 0 0 auto;
}

.global-search__input-body {
  display: flex;
  flex: 1 1 auto;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px;
  min-width: 0;
}

.global-search__input-chip {
  max-width: 100%;
}

.global-search__input-chip :deep(.v-chip__content) {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.global-search__input-field {
  position: relative;
  flex: 1 1 120px;
  min-width: 80px;
}

.global-search__input-ghost {
  position: absolute;
  inset: 0;
  display: block;
  overflow: hidden;
  padding: 0 2px;
  pointer-events: none;
  white-space: pre;
  font: inherit;
  line-height: 28px;
}

.global-search__input-ghost-pad {
  color: transparent;
}

.global-search__input-ghost-suffix {
  color: rgba(var(--v-theme-on-surface), 0.38);
}

.global-search__input-text {
  position: relative;
  z-index: 1;
  width: 100%;
  height: 28px;
  margin: 0;
  padding: 0 2px;
  border: 0;
  outline: none;
  background: transparent;
  color: inherit;
  font: inherit;
  line-height: 28px;
}

.global-search__input-clear {
  flex: 0 0 auto;
  align-self: center;
}

.global-search__body {
  min-height: 120px;
}

.global-search__results {
  border-top: thin solid rgba(var(--v-border-color), var(--v-border-opacity));
}

.global-search__results :deep(.v-virtual-scroll__item) {
  border-bottom: thin solid rgba(var(--v-border-color), calc(var(--v-border-opacity) * 0.5));
}

.global-search__section,
.global-search__group-header {
  height: 36px;
  display: flex;
  align-items: stretch;
  padding: 0;
  background: transparent;
}

.global-search__group-header {
  cursor: pointer;
}

.global-search__category {
  position: relative;
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  height: 100%;
  margin: 0;
  padding: 0 16px 0 18px;
  background: linear-gradient(90deg, rgba(var(--v-theme-primary), 0.14), rgba(var(--v-theme-primary), 0.03) 70%, transparent);
  border-bottom: 1px solid rgba(var(--v-theme-primary), 0.14);
  user-select: none;
  transition: background-color 0.15s ease;
}

.global-search__category::before {
  content: '';
  position: absolute;
  left: 0;
  top: 0;
  bottom: 0;
  width: 3px;
  background: rgb(var(--v-theme-primary));
  border-radius: 0 3px 3px 0;
}

.global-search__category--clickable:hover {
  background: linear-gradient(90deg, rgba(var(--v-theme-primary), 0.22), rgba(var(--v-theme-primary), 0.06) 70%, transparent);
}

.global-search__category-icon {
  color: rgb(var(--v-theme-primary));
}

.global-search__category-title {
  font-size: 0.75rem;
  font-weight: 700;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: rgba(var(--v-theme-on-surface), 0.87);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.global-search__item {
  height: 36px;
  font-size: 0.75rem;
  cursor: pointer;
  transition: background-color 0.15s ease;
}

.global-search__item:hover {
  background: rgba(var(--v-theme-primary), 0.06);
}

.global-search__item--active {
  background: rgba(var(--v-theme-primary), 0.12);
}

.global-search__item--active:hover {
  background: rgba(var(--v-theme-primary), 0.14);
}

.global-search__show-more {
  height: 36px;
  font-size: 0.75rem;
  cursor: pointer;
  color: rgb(var(--v-theme-primary));
  transition: background-color 0.15s ease;
}

.global-search__show-more:hover {
  background: rgba(var(--v-theme-primary), 0.06);
}

.global-search__reveal {
  flex: 0 0 auto;
  @media (any-pointer: coarse) {
    min-width: 44px;
    min-height: 44px;
  }
}

.global-search__item-title {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.global-search__matched-tags {
  flex: 0 0 auto;
  display: inline-flex;
  align-items: center;
  gap: 2px;
  max-width: 42%;
}

.global-search__matched-tag {
  max-width: 100%;
}

.global-search__matched-tag :deep(.v-chip__content) {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.global-search__matched-tag-more {
  min-width: 0;
  opacity: 0.8;
}

.global-search__item-title :deep(.global-search__hl) {
  background: rgba(var(--v-theme-primary), 0.22);
  color: inherit;
  font-weight: 700;
  border-radius: 2px;
  padding: 0 1px;
}

.global-search__matched-tag :deep(.global-search__hl) {
  background: rgb(var(--v-theme-primary));
  color: rgb(var(--v-theme-on-primary));
  font-weight: 700;
  border-radius: 3px;
  padding: 0 3px;
  box-decoration-break: clone;
  -webkit-box-decoration-break: clone;
}

.global-search__synonyms-label {
  opacity: 0.72;
  margin-right: 0.25rem;
}

.global-search__footer {
  position: sticky;
  bottom: 0;
  background: rgb(var(--v-theme-surface));
}

.global-search__reserved {
  visibility: hidden;
}

.global-search__tools {
  display: contents;
}

@media (max-width: 600px) {
  .global-search__input {
    display: grid;
    grid-template-columns: 20px minmax(0, 1fr) 28px;
    border-radius: 18px;
  }

  .global-search__input-body {
    grid-column: 2 / 3;
    grid-row: 1;
  }

  .global-search__input-clear {
    grid-area: 1 / 3;
  }

  .global-search__reserved,
  .global-search__tools:not(:has(.v-btn:not(.global-search__reserved))) {
    display: none;
  }

  .global-search__tools:has(.v-btn:not(.global-search__reserved)) {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    grid-area: 2 / 1 / 3 / -1;
  }
}

@media (hover: none), (pointer: coarse), (max-width: 600px) {
  .global-search__key-hints {
    display: none !important;
  }
}
</style>

<style scoped>
.global-search__setting-copy { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.global-search__setting mark, .global-search__documentation mark { color: rgb(var(--v-theme-primary)); background: rgba(var(--v-theme-primary), .16); border-radius: 3px; font-weight: 600; }
</style>

<style>
/* Диалог прижат к верху экрана: поле ввода не прыгает при появлении результатов */
.v-overlay.global-search-dialog {
  align-items: flex-start;
}

.v-overlay.global-search-dialog > .v-overlay__content {
  margin-top: 8vh;
  margin-bottom: 0;
  max-height: calc(100% - 8vh - 16px);
}
</style>
