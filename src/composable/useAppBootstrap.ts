import {subscribePlayerTheme} from '@/utils/playerThemeSync'
import {ref, onMounted, onBeforeUnmount, nextTick, watch} from 'vue'
import type { Ref } from 'vue'
import type { Handler } from 'mitt'
import {useRoute, useRouter} from 'vue-router'
import {useI18n} from 'vue-i18n'
import {loadLocale} from '@/i18n/loadLocale'
import {typedApi} from '@/services/typedApi'
import {getAuthToken, clearAuthToken} from '@/services/authSession'
import {refreshLockedConfig, refreshServerConfig, updateConfig} from '@/services/configService'
import {getWatchedFolders} from '@/services/watcherService'
import {getActiveWatchedFolders} from '@/services/watcherUtils'
import {useWatcher} from '@/composable/Watcher'
import {useAutoIdentifyNewMedia} from '@/composable/useAutoIdentifyNewMedia'
import {useAppStore} from '@/stores/app'
import {useSettingsStore} from '@/stores/settings'
import {useItemsStore, THUMB_BROADCAST_CHANNEL} from '@/stores/items'
import {useWatcherStore} from '@/stores/watcher'
import {useRegistrationStore} from '@/stores/registration'
import {useDialogsStore} from '@/stores/dialogs'
import {useEventBus} from '@/utils/eventBus'
import {useItemsListSync} from '@/composable/itemsListSync'
import {useAppShell} from '@/composable/appShell'
import {registerMetaCatalogLoader} from '@/composable/metaCatalog'
import {
  registerTagsCatalogLoader,
  registerTabsCatalogLoader,
  registerPlaylistsCatalogLoader,
  registerMediaTypesCatalogLoader,
} from '@/composable/appCatalogs'
import {useAppUpdater} from '@/composable/useAppUpdater'
import {openOnboardingIfNeeded} from '@/composable/useOnboarding'
import {prepareEmptyLibrary} from '@/composable/useEmptyLibraryLanding'
import {openWhatsNewIfNeeded} from '@/composable/useWhatsNew'
import {migrateOnboardingFromDbIfNeeded} from '@/services/onboardingConfig'
import {
  GLOBAL_APP_CONFIG_KEYS,
  migrateGlobalAppConfigFromDbIfNeeded,
  migrateMinimizeToTrayFromDbIfNeeded,
  readMinimizeToTrayFromStore,
  type GlobalAppConfigKey,
} from '@/services/globalAppConfig'
import {syncMinimizeToTray, syncShellLocale, syncAppMenuState, getElectronAPI} from '@/services/electronBridge'
import {isDesktopElectronUi} from '@/utils/electronUi'
import {openLowDbMigrationIfNeeded} from '@/composable/useLowDbMigration'
import {invalidateHomeMediaCache} from '@/composable/useHomeMedia'
import {useOperationsStore} from '@/stores/operations'
import {useAppTheme, watchSystemColorScheme} from '@/composable/useAppTheme'
import {useAppZoom} from '@/composable/useAppZoom'
import {useSystemMenuActions} from '@/composable/useSystemMenuActions'
import {useAppMenuCheckedState} from '@/composable/useAppMenuState'
import type {SystemMenuAction} from '@/types/systemMenu'
import {
  setAppWindowFocused,
  syncAppWindowFocusedFromDocument,
  syncWindowBackgroundClass,
} from '@/utils/windowFocus'
import {debounce} from '@/utils/debounce'
import {subscribeElectronIpc} from '@/utils/electronIpc'
import {relayLibraryEdits, applyPlayerMediaChange} from '@/composable/playerMediaSync'
import {usePlayerStore} from '@/stores/player'
import type {PlayerMediaChange} from '@shared/electron/ipc'
import {subscribeItemsListIpcRelay} from '@/composable/itemsListIpcRelay'
import {subscribeShowInLibraryRelay, useShowInLibrary} from '@/composable/useShowInLibrary'
import {useWindowMaximizedState} from '@/utils/windowMaximizedState'
import {useIdleAutoLock} from '@/composable/useIdleAutoLock'
import {formatStartupMark, resolveStartupT0} from '@shared/startupTimeline'
import {runBootstrapContentReady} from '@/composable/bootstrapReadyBarrier'
import {installNowPlayingMediaListener} from '@/utils/nowPlayingMedia'

const MARK_IMAGE_BROADCAST_CHANNEL = 'mediachips-mark-image-update'

function resolveRendererStartupT0(): number {
  const fromElectron = window.appInfo?.startupT0
  if (typeof fromElectron === 'number' && Number.isFinite(fromElectron) && fromElectron > 0) {
    return fromElectron
  }
  return resolveStartupT0()
}

function logRendererStartup(phase: string, t0: number): void {
  console.log(formatStartupMark(phase, t0))
}

interface UseAppBootstrapOptions {
  isPlayerWindow: Ref<boolean>
  appZoom: ReturnType<typeof useAppZoom> | null
}

type AppListField = 'mediaTypes' | 'tags' | 'meta' | 'tabs' | 'playlists'

export function useAppBootstrap({isPlayerWindow, appZoom}: UseAppBootstrapOptions) {
  const route = useRoute()
  const router = useRouter()
  const {locale} = useI18n()
  const store = useAppStore()
  const settingsStore = useSettingsStore()
  const itemsStore = useItemsStore()
  const watcherStore = useWatcherStore()
  const registrationStore = useRegistrationStore()
  const dialogsStore = useDialogsStore()
  const operationsStore = useOperationsStore()
  const eventBus = useEventBus()
  const listSync = useItemsListSync({fromPlayer: true})
  const {showInLibrary} = useShowInLibrary()
  const appShell = useAppShell()
  const {init: initAppUpdater} = useAppUpdater()
  const {runSystemMenuAction} = useSystemMenuActions({
    onLock: lockApp,
  })
  const {applyTheme} = useAppTheme()
  const stopPlayerThemeSync = isPlayerWindow.value
    ? subscribePlayerTheme(themeSettings => {
      settingsStore.updateMultiple(themeSettings)
      applyTheme()
    })
    : () => {}
  const stopSystemColorSchemeWatch = watchSystemColorScheme(() => {
    if (settingsStore.system_dark_mode === '1') applyTheme()
  })
  const {isWindowMaximized} = useWindowMaximizedState()
  const nativeMenuState = useAppMenuCheckedState()
  let stopNativeMenuStateSync: (() => void) | undefined

  function bindNativeAppMenuState(): void {
    if (isPlayerWindow.value || !isDesktopElectronUi()) return
    stopNativeMenuStateSync?.()
    stopNativeMenuStateSync = watch(
      nativeMenuState,
      (state) => {
        void syncAppMenuState(state)
      },
      {immediate: true},
    )
  }

  let handleAddMedia = async (_action?: () => void): Promise<void> => {}
  let cleanupMediaAdding: (() => void) | null = null

  const {updateWatcher, refreshWatcher, rescanWatcher, enableWatcherEvents} = useWatcher(store.localhost)
  useAutoIdentifyNewMedia()

  function startWatcherIfEnabled(): void {
    if (settingsStore.watchFolders !== '1') {
      return
    }

    const watched = getActiveWatchedFolders(watcherStore.folders)
    if (watched.length > 0) {
      updateWatcher(watched)
    }
  }

  async function ensureDeferredServices(): Promise<void> {
    const {useMediaAdding} = await import('@/composable/AddingMedia')
    const mediaAdding = useMediaAdding()
    handleAddMedia = mediaAdding.handleAddMedia
    cleanupMediaAdding = mediaAdding.cleanupEventListeners
  }

  const isAppReady = ref(false)
  const isShellReady = ref(false)
  let shellRevealSent = false

  function cleanupStalePlayerRoute(): void {
    if (route.query.player && !store.isElectron) {
      const query = {...route.query}
      delete query.player
      void router.replace({query})
    }
  }

  async function initSettings(): Promise<void> {
    const maxAttempts = 3
    for (let attempt = 1; attempt <= maxAttempts; attempt += 1) {
      try {
        const res = await typedApi.getSettings()
        const sets = res.data.reduce<Record<string, string>>((a, i) => {
          a[i.option] = i.value
          return a
        }, {})
        // Only non-empty DB values count — cleared migration stubs (`''`) must not
        // re-trigger clear PUTs on every boot (multiplies with Vite HMR reloads).
        const hadOnboardingInDb = res.data.some((row) =>
          (row.option === 'onboardingCompleted'
            || row.option === 'onboardingStep'
            || row.option === 'onboardingPaused')
          && row.value !== '',
        )
        const hadGlobalKeysInDb = res.data.reduce<Partial<Record<GlobalAppConfigKey, boolean>>>(
          (accumulator, row) => {
            if (
              GLOBAL_APP_CONFIG_KEYS.includes(row.option as GlobalAppConfigKey)
              && row.value !== ''
            ) {
              accumulator[row.option as GlobalAppConfigKey] = true
            }
            return accumulator
          },
          {},
        )
        const minimizeToTrayDbValue = res.data.find((row) => row.option === 'minimizeToTray')?.value

        settingsStore.updateMultiple(sets)
        await registrationStore.migrateRegistrationFromDbIfNeeded()
        await migrateOnboardingFromDbIfNeeded({ hadOnboardingInDb })
        try {
          await migrateGlobalAppConfigFromDbIfNeeded({ hadInDb: hadGlobalKeysInDb })
          await migrateMinimizeToTrayFromDbIfNeeded(minimizeToTrayDbValue)
        } catch (error) {
          console.warn('Failed to migrate global app settings:', error)
        }
        if (!isPlayerWindow.value && isDesktopElectronUi()) {
          void syncMinimizeToTray(readMinimizeToTrayFromStore())
        }
        cleanupStalePlayerRoute()
        store.isServerError = false
        return
      } catch {
        if (attempt < maxAttempts) {
          await new Promise((resolve) => window.setTimeout(resolve, 250 * attempt))
          continue
        }
        store.isServerError = true
      }
    }
  }

  async function loadList(field: AppListField): Promise<void> {
    try {
      switch (field) {
        case 'mediaTypes': {
          const res = await typedApi.getMediaTypes()
          store.mediaTypes = res.data
          break
        }
        case 'tags': {
          const res = await typedApi.getTags()
          store.tags = res.data.map((tag) => ({
            ...tag,
            metaId: tag.metaId ?? undefined,
            parentTagId: tag.parentTagId ?? null,
            name: tag.name ?? undefined,
            synonyms: tag.synonyms ?? undefined,
            color: tag.color ?? undefined,
            bookmark: tag.bookmark ?? undefined,
            country: tag.country ?? undefined,
            rating: tag.rating ?? undefined,
            views: tag.views ?? undefined,
          }))
          break
        }
        case 'meta': {
          const res = await typedApi.getMeta()
          store.meta = res.data
          break
        }
        case 'tabs': {
          const res = await typedApi.getTabs()
          store.tabs = res.data
          break
        }
        case 'playlists': {
          const res = await typedApi.getPlaylists()
          store.playlists = res.data
          break
        }
      }
    } catch {
    }
  }

  function handleUpdateWatcher(): void {
    refreshWatcher()
  }

  function handleRescanWatcher(): void {
    rescanWatcher()
  }

  async function applyLocale(): Promise<void> {
    await loadLocale(settingsStore.locale)
    locale.value = settingsStore.locale
    document.documentElement.lang = settingsStore.locale
    if (!isPlayerWindow.value && isDesktopElectronUi()) {
      void syncShellLocale(settingsStore.locale)
    }
  }

  async function tryRestoreSession(): Promise<boolean> {
    try {
      const res = await typedApi.getAuthStatus()
      if (!res.data.required) {
        store.isLocked = false
        return true
      }
      if (res.data.authenticated && getAuthToken()) {
        store.isLocked = false
        return true
      }
      clearAuthToken()
    } catch {
      if (settingsStore.passwordProtection !== '1') {
        store.isLocked = false
        return true
      }
      clearAuthToken()
    }

    store.isLocked = true
    return false
  }

  async function loadMainAppData(startupT0?: number): Promise<void> {
    if (startupT0 != null) logRendererStartup('catalogs start', startupT0)
    await Promise.all([
      getFolders(),
      loadList('mediaTypes'),
      loadList('tags'),
      loadList('meta'),
      loadList('tabs'),
      loadList('playlists'),
    ])
    if (startupT0 != null) logRendererStartup('catalogs end', startupT0)
  }

  async function getFolders(): Promise<void> {
    watcherStore.folders = await getWatchedFolders()
  }

  async function getMachineId(): Promise<void> {
    try {
      await registrationStore.ensureMachineId()
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error)
      console.warn('Failed to fetch machine id:', message)
    }
  }

  function runAutoRegistration(): void {
    registrationStore.tryAutoRegisterOnStartup().catch((error) => {
      console.error('Auto registration failed:', error)
    })
  }

  const saveWindowSize = debounce(() => {
    if (import.meta.env.MEDIA_CHIPS_DEMO) return
    const app_window = isPlayerWindow.value ? 'player' : 'win'
    const data = {
      [app_window]: {
        height: window.outerHeight,
        width: window.outerWidth,
        x: window.screenX,
        y: window.screenY,
        maximized: isWindowMaximized.value,
      },
    }
    void updateConfig(data)
  }, 500)

  const handleAboutApp = (): void => {
    dialogsStore.showAbout()
  }

  const handleShowDocumentation = (): void => {
    appShell.showDocumentation('app')
  }

  const handleShowFeedback = (): void => {
    dialogsStore.openFeedback()
  }

  const handleMenuAction = (action: unknown): void => {
    void runSystemMenuAction(String(action) as SystemMenuAction)
  }

  const handleLockApp = (): void => {
    lockApp()
  }

  const handleThumbBroadcast = (event: MessageEvent<{ id?: number }>): void => {
    const id = event?.data?.id
    if (id != null) {
      itemsStore.refreshThumb(id, {broadcast: false})
    }
  }

  const handleUpdateVideoFramesImpl = (id: number): void => {
    itemsStore.refreshThumb(id)
  }

  const handleUpdateVideoFrames: Handler = (event) => {
    handleUpdateVideoFramesImpl(Number(event))
  }

  let unsubscribeAboutApp: (() => void) | void | undefined
  let unsubscribeShowDocumentation: (() => void) | void | undefined
  let unsubscribeShowFeedback: (() => void) | void | undefined
  let unsubscribeMenuAction: (() => void) | void | undefined
  let unsubscribeLockApp: (() => void) | void | undefined
  let unsubscribeTrayMinimizeHint: (() => void) | void | undefined
  let unsubscribeZoomChanged: (() => void) | void | undefined
  let unsubscribeWindowBlur: (() => void) | void | undefined
  let unsubscribeWindowFocus: (() => void) | void | undefined
  let stopWindowBackgroundClassSync: (() => void) | undefined
  let unsubscribeItemsListRelay: (() => void) | undefined
  let unsubscribeShowInLibrary: (() => void) | undefined
  let thumbBroadcastChannel: BroadcastChannel | null = null
  let markImageChannel: BroadcastChannel | null = null
  let unbindMarkImageRelay: (() => void) | null = null
  let playerElectronListenersRegistered = false

  function lockApp(): void {
    clearAuthToken()
    void typedApi.logout().catch(() => {})
    store.isLocked = true
  }

  const idleAutoLock = isPlayerWindow.value
    ? null
    : useIdleAutoLock({lockApp})

  function setupWindowFocusTracking(): void {
    stopWindowBackgroundClassSync = watch(
      () => store.window.focused,
      (focused) => syncWindowBackgroundClass(focused),
      {immediate: true},
    )
    if (store.isElectron) {
      // Electron blur/focus/occlusion from main is authoritative (macOS Spaces safe).
      // Document focus alone is unreliable when MediaChips sits on another desktop.
      unsubscribeWindowBlur = subscribeElectronIpc('blur', () => setAppWindowFocused(false))
      unsubscribeWindowFocus = subscribeElectronIpc('focus', () => setAppWindowFocused(true))
      void getElectronAPI()?.invoke?.('isMainWindowFocused').then((facing) => {
        setAppWindowFocused(Boolean(facing))
      }).catch(() => {
        // Keep store default (true). Forcing false locked hover with zero reaction.
      })
      return
    }

    syncAppWindowFocusedFromDocument()
    window.addEventListener('focus', syncAppWindowFocusedFromDocument)
    window.addEventListener('blur', syncAppWindowFocusedFromDocument)
    document.addEventListener('visibilitychange', syncAppWindowFocusedFromDocument)
  }

  function teardownWindowFocusTracking(): void {
    stopWindowBackgroundClassSync?.()
    stopWindowBackgroundClassSync = undefined
    syncWindowBackgroundClass(true)
    window.removeEventListener('focus', syncAppWindowFocusedFromDocument)
    window.removeEventListener('blur', syncAppWindowFocusedFromDocument)
    document.removeEventListener('visibilitychange', syncAppWindowFocusedFromDocument)
    unsubscribeWindowBlur?.()
    unsubscribeWindowFocus?.()
    unsubscribeWindowBlur = undefined
    unsubscribeWindowFocus = undefined
  }

  let unsubscribeLibraryEdits: (() => void) | undefined
  function setupPlayerElectronListeners(): void {
    if (!store.isElectron || playerElectronListenersRegistered) return

    playerElectronListenersRegistered = true
    if (isPlayerWindow.value) {
      const player = usePlayerStore()
      unsubscribeLibraryEdits = subscribeElectronIpc('playerMediaChange', data => {
        applyPlayerMediaChange(player, data as PlayerMediaChange)
      })
      bindThumbBroadcast()
    } else {
      unsubscribeLibraryEdits = relayLibraryEdits(itemsStore)
    }
    unsubscribeItemsListRelay = subscribeItemsListIpcRelay({
      getItemsFromDb: (event) => listSync.getItemsFromDb(event),
      updateVideoFrames: (id) => itemsStore.refreshThumb(id, {broadcast: false}),
      removeEntitiesFromState: (event) => listSync.removeEntitiesFromState(event),
    })
    if (!isPlayerWindow.value) {
      unsubscribeShowInLibrary = subscribeShowInLibraryRelay((payload) => {
        if (!store.isLocked) void showInLibrary(payload)
      })
    }

    window.addEventListener('resize', saveWindowSize)
  }

  function teardownPlayerElectronListeners(): void {
    unsubscribeLibraryEdits?.()
    unsubscribeLibraryEdits = undefined
    unsubscribeItemsListRelay?.()
    unsubscribeItemsListRelay = undefined
    unsubscribeShowInLibrary?.()
    unsubscribeShowInLibrary = undefined
    playerElectronListenersRegistered = false
  }

  function notifyMainWindowReady(): void {
    if (!window.electronAPI?.send || shellRevealSent || isPlayerWindow.value) return
    shellRevealSent = true
    window.electronAPI.send('main-app-ready')
  }

  function waitForPaintFrame(timeoutMs = 250): Promise<void> {
    return new Promise((resolve) => {
      let settled = false
      const finish = () => {
        if (settled) return
        settled = true
        resolve()
      }

      requestAnimationFrame(finish)
      window.setTimeout(finish, timeoutMs)
    })
  }

  async function revealAppShell(): Promise<void> {
    if (!isShellReady.value) {
      await nextTick()
      isShellReady.value = true
      await nextTick()
    }

    // Notify Electron before waiting for a paint frame: rAF does not run
    // reliably while the main BrowserWindow is still hidden (show: false).
    notifyMainWindowReady()
    await waitForPaintFrame()
  }

  let unbindNowPlayingMedia: (() => void) | null = null

  function bindThumbBroadcast() {
    if (thumbBroadcastChannel || typeof BroadcastChannel === 'undefined') return
    thumbBroadcastChannel = new BroadcastChannel(THUMB_BROADCAST_CHANNEL)
    thumbBroadcastChannel.addEventListener('message', handleThumbBroadcast)
  }

  // Separate-player playback lives in another window's Pinia store; mirror its media id for grid cards.
  function bindNowPlayingMediaRelay(): void {
    if (isPlayerWindow.value || unbindNowPlayingMedia) return
    unbindNowPlayingMedia = installNowPlayingMediaListener()
  }

  function unbindNowPlayingMediaRelay(): void {
    unbindNowPlayingMedia?.()
    unbindNowPlayingMedia = null
  }

  // Marker pictures saved in the standalone player must refresh the marker cards in the main window:
  // the event bus is per window, so the player forwards `updateMarkImage` over a BroadcastChannel.
  function bindMarkImageRelay(): void {
    if (typeof BroadcastChannel === 'undefined' || markImageChannel) return
    markImageChannel = new BroadcastChannel(MARK_IMAGE_BROADCAST_CHANNEL)
    if (isPlayerWindow.value) {
      const forward: Handler = (markId) => markImageChannel?.postMessage({markId})
      eventBus.on('updateMarkImage', forward)
      unbindMarkImageRelay = () => eventBus.off('updateMarkImage', forward)
    } else {
      markImageChannel.addEventListener('message', handleMarkImageBroadcast)
      unbindMarkImageRelay = () => markImageChannel?.removeEventListener('message', handleMarkImageBroadcast)
    }
  }

  function handleMarkImageBroadcast(event: MessageEvent<{markId?: number | string}>): void {
    const markId = event?.data?.markId
    if (markId != null) eventBus.emit('updateMarkImage', markId)
  }

  function unbindMarkImageChannel(): void {
    unbindMarkImageRelay?.()
    unbindMarkImageRelay = null
    markImageChannel?.close()
    markImageChannel = null
  }

  function notifyPlayerReady(): void {
    if (store.isElectron && window.electronAPI?.send) {
      window.electronAPI.send('player-ready')
    }
  }

  function loadPlayerBackgroundData(): void {
    void loadList('mediaTypes')
    // The standalone player window has its own stores: the mark form's tag picker
    // needs the tag categories (and the tag catalog for colors/names) or it stays empty.
    void loadList('meta')
    void loadList('tags')
    void getMachineId()
  }

  const handleAddMediaEvent: Handler = (event) => {
    void handleAddMedia(typeof event === 'function' ? event as () => void : undefined)
  }

  const handleDatabaseChanged: Handler = async () => {
    invalidateHomeMediaCache()
    store.isServerError = false
    store.is_app_ready = false
    isAppReady.value = false
    itemsStore.$reset()
    // Drop the previous library's free-tier size so Home CTAs are not blocked by a stale cap.
    registrationStore.libraryCount = 0
    await registrationStore.reloadRegistrationFromConfig()
    await initSettings()
    await loadMainAppData()
    if (!store.isServerError) {
      await markAppReady()
      await registrationStore.refreshLibraryCount()
      // Routes can reference IDs from the previous database.
      await router.push('/')
    }
  }

  const handleAuthenticated: Handler = () => {
    // Settings and /api/config were fetched before login with API keys blanked
    // by the server; reload them so screens like TMDB settings don't show (and
    // re-save) an empty key.
    void refreshServerConfig()
      .catch((error: unknown) => console.warn('Failed to refresh config after login:', error))
      .then(() => initSettings())
      .then(() => loadMainAppData())
      .then(() => {
        startWatcherIfEnabled()
        return markAppReady()
      })
  }

  let unregisterMetaCatalogLoader: (() => void) | null = null
  let unregisterTagsCatalogLoader: (() => void) | null = null
  let unregisterTabsCatalogLoader: (() => void) | null = null
  let unregisterPlaylistsCatalogLoader: (() => void) | null = null
  let unregisterMediaTypesCatalogLoader: (() => void) | null = null

  function bindMainAppEventBus(): void {
    unregisterMetaCatalogLoader = registerMetaCatalogLoader(() => loadList('meta'))
    unregisterTagsCatalogLoader = registerTagsCatalogLoader(() => loadList('tags'))
    unregisterTabsCatalogLoader = registerTabsCatalogLoader(() => loadList('tabs'))
    unregisterPlaylistsCatalogLoader = registerPlaylistsCatalogLoader(() => loadList('playlists'))
    unregisterMediaTypesCatalogLoader = registerMediaTypesCatalogLoader(() => loadList('mediaTypes'))
    eventBus.on('update:watcher', handleUpdateWatcher)
    eventBus.on('rescan:watcher', handleRescanWatcher)
    eventBus.on('addMedia', handleAddMediaEvent)
    eventBus.on('updateVideoFrames', handleUpdateVideoFrames)
    eventBus.on('app:database-changed', handleDatabaseChanged)
    eventBus.on('app:authenticated', handleAuthenticated)
  }

  function unbindMainAppEventBus(): void {
    unregisterMetaCatalogLoader?.()
    unregisterMetaCatalogLoader = null
    unregisterTagsCatalogLoader?.()
    unregisterTagsCatalogLoader = null
    unregisterTabsCatalogLoader?.()
    unregisterTabsCatalogLoader = null
    unregisterPlaylistsCatalogLoader?.()
    unregisterPlaylistsCatalogLoader = null
    unregisterMediaTypesCatalogLoader?.()
    unregisterMediaTypesCatalogLoader = null
    eventBus.off('update:watcher', handleUpdateWatcher)
    eventBus.off('rescan:watcher', handleRescanWatcher)
    eventBus.off('addMedia', handleAddMediaEvent)
    eventBus.off('updateVideoFrames', handleUpdateVideoFrames)
    eventBus.off('app:database-changed', handleDatabaseChanged)
    eventBus.off('app:authenticated', handleAuthenticated)
    eventBus.off('app:authenticated', handlePlayerAuthenticated)
  }

  async function markAppReady(): Promise<void> {
    await nextTick()
    isAppReady.value = true
    store.is_app_ready = true
    runAutoRegistration()
    void settleFreeLibraryCapOnStartup()
    if (!operationsStore.migrationLowDb.dialog) {
      openOnboardingIfNeeded(isPlayerWindow.value)
      void openWhatsNewIfNeeded(isPlayerWindow.value)
      if (!isPlayerWindow.value) {
        void prepareEmptyLibrary()
      }
    }
    await nextTick()
  }

  function settleFreeLibraryCapOnStartup(): void {
    // Pro access first: the cap migration marks fresh installs as settled, which would make them
    // look like existing installs. If Pro access could not be settled yet, the cap waits for the next launch.
    import('@/services/proAccessConfig')
      .then(async ({settleProAccessWithRetry, announceProTrialEndIfNeeded}) => {
        if (!await settleProAccessWithRetry()) return false
        await announceProTrialEndIfNeeded()
        return true
      })
      .catch((error) => {
        console.warn('Failed to settle Pro access:', error)
        return false
      })
      .then(async (proSettled) => {
        if (!proSettled) return
        const {settleFreeLibraryCapIfNeeded} = await import('@/services/freeLibraryCapConfig')
        await settleFreeLibraryCapIfNeeded()
      })
      .catch((error) => {
        console.warn('Failed to settle free library cap:', error)
      })
  }

  // The window warms up before it gets the main window's session, so on a protected
  // library the server refused its first requests.
  const handlePlayerAuthenticated: Handler = () => {
    loadPlayerBackgroundData()
    void initSettings()
  }

  async function bootstrapPlayerWindow(): Promise<void> {
    eventBus.on('app:authenticated', handlePlayerAuthenticated)
    setupPlayerElectronListeners()
    bindMarkImageRelay()
    store.is_app_ready = true
    isAppReady.value = true
    notifyPlayerReady()

    const settingsPromise = initSettings()
      .then(async () => {
        applyTheme()
        await applyLocale()
      })
      .catch(() => {
        store.isServerError = true
      })

    loadPlayerBackgroundData()
    await settingsPromise
  }

  async function bootstrapMainApp(): Promise<void> {
    const startupT0 = resolveRendererStartupT0()
    store.is_app_ready = false
    isAppReady.value = false
    isShellReady.value = false
    shellRevealSent = false

    // Swap splash → main BrowserWindow as soon as Vue mounts (in-app splash still
    // covers chrome). Do not wait for settings/locale — that delayed "window appears".
    notifyMainWindowReady()
    logRendererStartup('vue mount / main-app-ready', startupT0)

    // After a reload the session is still there, but Electron hands over the pre-login config.
    if (getAuthToken()) {
      await refreshLockedConfig().catch((error: unknown) => {
        console.warn('Failed to refresh config for the restored session:', error)
      })
    }
    await initSettings()
    logRendererStartup('settings ready', startupT0)
    applyTheme()
    await applyLocale()
    logRendererStartup('locale ready', startupT0)
    bindNativeAppMenuState()

    // Reveal the app chrome before heavy startup work (plugins, catalogs).
    await revealAppShell()
    logRendererStartup('shell ready', startupT0)

    if (store.isElectron) {
      unsubscribeMenuAction = subscribeElectronIpc('menuAction', handleMenuAction)
      unsubscribeAboutApp = subscribeElectronIpc('aboutApp', handleAboutApp)
      unsubscribeShowDocumentation = subscribeElectronIpc('showDocumentation', handleShowDocumentation)
      unsubscribeShowFeedback = subscribeElectronIpc('showFeedback', handleShowFeedback)
      unsubscribeLockApp = subscribeElectronIpc('lockApp', handleLockApp)
      void import('@/composable/useTrayMinimizeHint').then(({setupTrayMinimizeHint}) => {
        unsubscribeTrayMinimizeHint = setupTrayMinimizeHint()
      })
    }

    void openLowDbMigrationIfNeeded(isPlayerWindow.value)

    if (store.isElectron && window.electronAPI?.updater) {
      void initAppUpdater({
        checkAtStartup: settingsStore.checkForUpdatesAtStartup === '1',
      })
    }

    const authenticated = await tryRestoreSession()
    logRendererStartup(authenticated ? 'session restored' : 'session locked', startupT0)

    if (appZoom) {
      await appZoom.initFromSettings()
      window.addEventListener('keydown', appZoom.handleKeydown)
      window.addEventListener('wheel', appZoom.blockPinchZoom, {passive: false})

      if (store.isElectron) {
        unsubscribeZoomChanged = subscribeElectronIpc('zoom-changed', (...args: unknown[]) => {
          void appZoom.syncFromElectron(Number(args[0]))
        })
      }
    }

    try {
      if (authenticated) {
        // Plugins and machine id start with catalogs but must not delay first content.
        await runBootstrapContentReady({
          loadCatalogs: () => loadMainAppData(startupT0),
          onContentReady: async () => {
            await markAppReady()
            logRendererStartup('isAppReady', startupT0)
          },
          bootstrapPlugins: async () => {
            logRendererStartup('plugins start', startupT0)
            try {
              const {usePluginsStore} = await import('@/stores/plugins')
              await usePluginsStore().bootstrap()
              logRendererStartup('plugins end', startupT0)
            } catch (error) {
              console.error('Failed to bootstrap plugins:', error)
              logRendererStartup('plugins end (failed)', startupT0)
              throw error
            }
          },
          ensureMachineId: async () => {
            await getMachineId()
            logRendererStartup('machineId end', startupT0)
          },
        })
      }

      await ensureDeferredServices().catch((error) => {
        console.error('Deferred services failed to load:', error)
      })

      startWatcherIfEnabled()
      enableWatcherEvents()

      bindMainAppEventBus()
      bindMarkImageRelay()
      bindNowPlayingMediaRelay()

      bindThumbBroadcast()
    } finally {
      if (authenticated && !isAppReady.value) {
        await markAppReady()
        logRendererStartup('isAppReady', startupT0)
      }
    }

    if (store.isElectron) {
      setupPlayerElectronListeners()
    }
  }

  onMounted(async () => {
    setupWindowFocusTracking()

    if (isPlayerWindow.value) {
      await bootstrapPlayerWindow()
      return
    }

    await bootstrapMainApp()
  })

  onBeforeUnmount(() => {
    store.is_app_ready = false
    isAppReady.value = false
    isShellReady.value = false
    shellRevealSent = false
    cleanupMediaAdding?.()
    stopNativeMenuStateSync?.()
    stopSystemColorSchemeWatch()
    stopPlayerThemeSync()
    unbindMainAppEventBus()
    unbindMarkImageChannel()
    unbindNowPlayingMediaRelay()
    thumbBroadcastChannel?.removeEventListener('message', handleThumbBroadcast)
    thumbBroadcastChannel?.close()
    thumbBroadcastChannel = null
    window.removeEventListener('resize', saveWindowSize)
    saveWindowSize.cancel()
    teardownPlayerElectronListeners()
    unsubscribeAboutApp?.()
    unsubscribeShowDocumentation?.()
    unsubscribeShowFeedback?.()
    unsubscribeMenuAction?.()
    unsubscribeLockApp?.()
    unsubscribeTrayMinimizeHint?.()
    unsubscribeZoomChanged?.()
    teardownWindowFocusTracking()
    idleAutoLock?.stop()

    if (appZoom) {
      window.removeEventListener('keydown', appZoom.handleKeydown)
      window.removeEventListener('wheel', appZoom.blockPinchZoom)
    }
  })

  return {
    isAppReady,
    isShellReady,
  }
}
