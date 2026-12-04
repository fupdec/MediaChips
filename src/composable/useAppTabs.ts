import {computed, ref, watch} from 'vue'
import {useRoute, useRouter} from 'vue-router'
import {useI18n} from 'vue-i18n'
import orderBy from 'lodash/orderBy'
import {useAppStore} from '@/stores/app'
import {useContextMenu} from '@/stores/contextMenu'
import {useDialogsStore} from '@/stores/dialogs'
import {typedApi} from '@/services/typedApi'
import {reloadTabsCatalog} from '@/composable/appCatalogs'
import {getTabUrl} from '@/services/routeService'
import {resolveTagThumbDisplayUrl} from '@/utils/thumbSource'
import {tagCardMenuFields} from '@/components/app/contextMenuDetail'
import {useNavigationLayout} from '@/composable/useNavigationLayout'
import {setOption} from '@/services/settingsService'
import type {Tab} from '@/types/stores'

/** Same rule as the tag card placeholder: first + last word initials, or two letters of a single word. */
export function getTabInitials(name: unknown): string {
  const words = String(name ?? '').trim().split(/\s+/).filter(Boolean)
  const letters = words.length > 1
    ? [words[0], words[words.length - 1]].map((word) => Array.from(word)[0])
    : Array.from(words[0] ?? '').slice(0, 2)
  return letters.join('').toUpperCase()
}

// Tag tabs show the tag image instead of the shared category icon so tabs of one category stay distinguishable.
// Image types are tried in order (avatar, then main); a 404 moves on to the next one. With no image left the
// tab shows the tag's initials. When the user picked an icon for the tab, that icon is always shown.
const TAB_IMAGE_TYPES = ['avatar', 'main'] as const
const failedKey = (tabId: number | string | undefined, type: string) => `${tabId}:${type}`

/**
 * State and actions of the open tabs, shared by the tab row in the header and the tab list in the
 * sidebar: ordered local copy (drag-reorderable), images, closing and the tab context menu.
 */
export function useAppTabs() {
  const appStore = useAppStore()
  const router = useRouter()
  const route = useRoute()
  const contextMenuStore = useContextMenu()
  const dialogsStore = useDialogsStore()
  const {t} = useI18n()
  const {useBottomBar} = useNavigationLayout()

  const tabs = ref<Tab[]>([])
  const draggedTabIndex = ref<number | null>(null)
  const knownTabIds = ref(new Set<number>())
  const newlyAddedTabIds = ref(new Set<number>())
  const failedTabImages = ref(new Set<string>())

  const storeTabs = computed(() => appStore.tabs)

  /** Tag tab that still uses its category's icon, i.e. the user did not pick an icon of their own. */
  const isAutoImageTab = (tab: Tab): boolean => {
    const metaId = Number(tab.metaId)
    if (!Number(tab.tagId) || !metaId || !appStore.dbPath) return false
    // A tab is created with its category's icon, so a different icon means the user picked one on purpose.
    const metaIcon = appStore.meta.find((entry) => entry.id === metaId)?.icon
    return !(tab.icon && metaIcon && tab.icon !== metaIcon)
  }

  const nextImageType = (tab: Tab) =>
    TAB_IMAGE_TYPES.find((candidate) => !failedTabImages.value.has(failedKey(tab.id, candidate)))

  const getTabAvatar = (tab: Tab): string | null => {
    if (!isAutoImageTab(tab)) return null
    const type = nextImageType(tab)
    if (!type) return null
    return resolveTagThumbDisplayUrl({
      dbPath: appStore.dbPath,
      metaId: Number(tab.metaId),
      tagId: Number(tab.tagId),
      type,
    })
  }

  const showTabInitials = (tab: Tab): boolean =>
    isAutoImageTab(tab) && !nextImageType(tab) && getTabInitials(tab.name).length > 0

  const onAvatarError = (tab: Tab) => {
    if (tab.id == null) return
    const type = nextImageType(tab)
    if (!type) return
    failedTabImages.value = new Set(failedTabImages.value).add(failedKey(tab.id, type))
  }

  const syncTabs = (next: Tab[], trackNew = false) => {
    const nextTabs = orderBy([...next], 'order')
    const nextIds = new Set(
      nextTabs
        .map((tab) => tab.id)
        .filter((id): id is number => id != null),
    )

    if (trackNew) {
      const addedIds = [...newlyAddedTabIds.value]
      for (const id of nextIds) {
        if (!knownTabIds.value.has(id)) addedIds.push(id)
      }
      newlyAddedTabIds.value = new Set(addedIds)
    }

    knownTabIds.value = nextIds
    tabs.value = nextTabs
  }

  syncTabs(storeTabs.value)
  watch(storeTabs, (val) => syncTabs(val, true))

  const isNewlyAddedTab = (tabId: number | string | null | undefined): boolean =>
    tabId != null && newlyAddedTabIds.value.has(Number(tabId))

  const onTabEnterEnd = (tabId: number | string | null | undefined): void => {
    if (tabId == null) return
    const nextIds = new Set(newlyAddedTabIds.value)
    nextIds.delete(Number(tabId))
    newlyAddedTabIds.value = nextIds
  }

  // Tab ids are numbers while the route query holds strings, so compare as strings.
  const isTabActive = (tabId: number | string | null | undefined): boolean =>
    tabId != null && String(route.query.tabId ?? '') === String(tabId)

  function startDrag(event: {oldIndex: number}) {
    draggedTabIndex.value = event.oldIndex
  }

  async function endDrag() {
    draggedTabIndex.value = null
    try {
      await Promise.all(
        tabs.value
          .map((tab, index) => ({id: tab.id, order: index}))
          .filter((tab): tab is {id: number; order: number} => tab.id != null)
          .map((tab) => typedApi.updateTab(tab.id, tab)),
      )
      void reloadTabsCatalog()
    } catch (error) {
      console.error('Error reordering tabs:', error)
    }
  }

  const deleteTabs = async (tabsToDelete: Tab[]) => {
    for (const tab of tabsToDelete) {
      if (tab.id != null) await typedApi.deleteTab(Number(tab.id))
    }
    void reloadTabsCatalog()
  }

  const changeRoute = (tabIndex: number) => {
    const tab = tabs.value[tabIndex]
    if (tab) void router.push(getTabUrl({...tab, url: tab.url ?? '/'}))
  }

  const closeTab = async (e: Event, tabId: number | string) => {
    e.preventDefault()
    if (isTabActive(tabId)) void router.push('/')
    await typedApi.deleteTab(Number(tabId))
    void reloadTabsCatalog()
  }

  const closeTabsAfter = async (index: number) => {
    if (index < -1) return
    const indexCurrent = tabs.value.findIndex((tab) => isTabActive(tab.id))
    if (indexCurrent > index) changeRoute(index)
    await deleteTabs(tabs.value.slice(index + 1))
  }

  const closeTabsOther = async (tabId: number | string, index: number) => {
    const tabsToClose = tabs.value.filter((tab) => tab.id !== tabId)
    if (route.query.tabId && !isTabActive(tabId)) changeRoute(index)
    await deleteTabs(tabsToClose)
  }

  const closeTabsAll = async () => {
    if (route.query.tabId) void router.push('/')
    await deleteTabs(tabs.value)
  }

  /** `vertical` words "close tabs to the right" as "below" for the sidebar list. */
  const showContextMenu = (e: MouseEvent, tabId: number | string, index: number, vertical = false) => {
    e.preventDefault()
    // A tag tab shows that tag's card next to its menu, grown out of the tab.
    const tab = tabs.value[index]
    const tagCard = tab ? tagCardMenuFields(e, {id: tab.tagId, metaId: tab.metaId, name: tab.name}) : {}

    contextMenuStore.showContextMenu({
      x: e.clientX,
      y: e.clientY,
      content: [
        {
          name: t('tabs.edit_tab'),
          type: 'item',
          icon: 'pencil',
          action: () => {
            const target = tabs.value[index]
            if (target) dialogsStore.editTab(target)
          },
        },
        {type: 'divider'},
        {
          name: t('tabs.close_tab'),
          type: 'item',
          icon: 'close',
          action: () => {
            void closeTab(e, tabId)
          },
        },
        {
          name: vertical ? t('tabs.close_tabs_below') : t('tabs.close_tabs_right'),
          type: 'item',
          icon: vertical ? 'format-vertical-align-bottom' : 'format-horizontal-align-right',
          action: () => {
            void closeTabsAfter(index)
          },
          disabled: tabs.value.length - 1 == index,
        },
        {
          name: t('tabs.close_other_tabs'),
          type: 'item',
          icon: 'swap-horizontal',
          action: () => {
            void closeTabsOther(tabId, index)
          },
          disabled: tabs.value.length == 1,
        },
        {
          name: t('tabs.close_all_tabs'),
          type: 'item',
          icon: 'table-row-remove',
          action: () => {
            void closeTabsAll()
          },
        },
        // Moves the tab list between the header and the sidebar. Bottom-bar navigation has no
        // sidebar, so the header row offers nothing there.
        ...(vertical || !useBottomBar.value
          ? [
              {type: 'divider'},
              {
                name: vertical ? t('tabs.show_in_header') : t('tabs.move_to_sidebar'),
                type: 'item',
                icon: vertical ? 'arrow-up' : 'dock-left',
                action: () => {
                  void setOption(vertical ? '0' : '1', 'tabsInSidebar')
                },
              },
            ]
          : []),
      ],
      ...tagCard,
    })
  }

  return {
    tabs,
    draggedTabIndex,
    getTabUrl,
    getTabAvatar,
    showTabInitials,
    getInitials: getTabInitials,
    onAvatarError,
    isNewlyAddedTab,
    onTabEnterEnd,
    isTabActive,
    startDrag,
    endDrag,
    closeTab,
    showContextMenu,
  }
}
