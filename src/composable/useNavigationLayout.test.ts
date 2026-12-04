import { describe, it, expect, beforeEach, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { ref } from 'vue'
import { useNavigationLayout } from './useNavigationLayout'

const mobileRef = ref(false)

vi.mock('vuetify', () => ({
  useDisplay: () => ({
    mobile: mobileRef,
  }),
}))

describe('useNavigationLayout', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    mobileRef.value = false
  })

  it('uses bottom bar when the setting is enabled', async () => {
    const { useSettingsStore } = await import('@/stores/settings')
    const settingsStore = useSettingsStore()
    settingsStore.bottomBar = '1'

    const { useBottomBar } = useNavigationLayout()

    expect(useBottomBar.value).toBe(true)
  })

  it('uses bottom bar on mobile even when the setting is disabled', async () => {
    const { useSettingsStore } = await import('@/stores/settings')
    const settingsStore = useSettingsStore()
    settingsStore.bottomBar = '0'
    mobileRef.value = true

    const { useBottomBar } = useNavigationLayout()

    expect(useBottomBar.value).toBe(true)
  })

  it('uses sidebar layout on desktop when bottom bar is disabled', async () => {
    const { useSettingsStore } = await import('@/stores/settings')
    const settingsStore = useSettingsStore()
    settingsStore.bottomBar = '0'

    const { useBottomBar } = useNavigationLayout()

    expect(useBottomBar.value).toBe(false)
  })

  it('enables sidebar chrome from the setting on desktop', async () => {
    const { useSettingsStore } = await import('@/stores/settings')
    const settingsStore = useSettingsStore()
    settingsStore.sidebarChrome = '1'

    const { useSidebarChrome } = useNavigationLayout()

    expect(useSidebarChrome.value).toBe(true)
  })

  it('enables the compact header by default', () => {
    const { useSidebarChrome } = useNavigationLayout()

    expect(useSidebarChrome.value).toBe(true)
  })

  it('respects an explicitly disabled compact header', async () => {
    const { useSettingsStore } = await import('@/stores/settings')
    useSettingsStore().updateMultiple({sidebarChrome: '0'})

    const { useSidebarChrome } = useNavigationLayout()

    expect(useSidebarChrome.value).toBe(false)
  })

  it('lets the preview query force sidebar chrome', () => {
    const { useSidebarChrome } = useNavigationLayout({ forceSidebarChrome: true })

    expect(useSidebarChrome.value).toBe(true)
  })

  it('keeps the compact header with bottom-bar navigation', async () => {
    const { useSettingsStore } = await import('@/stores/settings')
    const settingsStore = useSettingsStore()
    settingsStore.sidebarChrome = '1'
    settingsStore.bottomBar = '1'

    const { useBottomBar, useSidebarChrome } = useNavigationLayout()

    expect(useBottomBar.value).toBe(true)
    expect(useSidebarChrome.value).toBe(true)
  })

  it('keeps tabs in the header by default', () => {
    const { useSidebarTabs } = useNavigationLayout()

    expect(useSidebarTabs.value).toBe(false)
  })

  it('moves tabs to the sidebar when the option is on, also with a hidden sidebar', async () => {
    const { useSettingsStore } = await import('@/stores/settings')
    const settingsStore = useSettingsStore()
    settingsStore.tabsInSidebar = '1'

    const { useSidebarTabs } = useNavigationLayout()
    expect(useSidebarTabs.value).toBe(true)

    settingsStore.sidebarCollapsed = '1'
    expect(useSidebarTabs.value).toBe(true)
  })

  it('keeps tabs in the header with bottom-bar navigation', async () => {
    const { useSettingsStore } = await import('@/stores/settings')
    const settingsStore = useSettingsStore()
    settingsStore.tabsInSidebar = '1'
    mobileRef.value = true

    const { useSidebarTabs } = useNavigationLayout()

    expect(useSidebarTabs.value).toBe(false)
  })
})
