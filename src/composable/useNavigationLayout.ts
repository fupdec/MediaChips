import { computed } from 'vue'
import { useDisplay } from 'vuetify'
import { useSettingsStore } from '@/stores/settings'

export interface NavigationLayoutOptions {
  /** Turns the sidebar chrome on regardless of the setting (`?chromePreview=sidebar`). */
  forceSidebarChrome?: boolean
}

export function useNavigationLayout(options: NavigationLayoutOptions = {}) {
  const { mobile } = useDisplay()
  const settingsStore = useSettingsStore()

  const useBottomBar = computed(() =>
    settingsStore.bottomBar === '1' || mobile.value,
  )

  /**
   * Window chrome without the top app bar: page actions and tabs sit above the content and the
   * utilities (search, notifications) live in the sidebar header. With bottom-bar navigation
   * there is no sidebar, so the utilities stay in that compact content header.
   */
  const useSidebarChrome = computed(() =>
    settingsStore.sidebarChrome === '1' || options.forceSidebarChrome === true,
  )

  /**
   * Open tabs are listed only in the sidebar, never in the header (also while the sidebar is
   * hidden: they show when it peeks out). Bottom-bar navigation has no sidebar, so there they
   * stay in the header instead of disappearing.
   */
  const useSidebarTabs = computed(() =>
    settingsStore.tabsInSidebar === '1' && !useBottomBar.value,
  )

  return {
    mobile,
    useBottomBar,
    useSidebarChrome,
    useSidebarTabs,
  }
}
