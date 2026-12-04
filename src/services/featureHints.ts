export type FeatureHintDefinition = {
  id: string
  /** CSS selector(s) for ElementSpotlight. */
  selector: string | string[]
  titleKey: string
  bodyKey: string
  /** Prefer media list routes only. */
  routeTypes?: Array<'media'>
  /** Expand the browser sidebar before measuring the target. */
  ensureSidebarExpanded?: boolean
  /** Optional second button that applies the feature right from the tip (the hint is then marked seen). */
  action?: {
    labelKey: string
    run: () => void | Promise<void>
  }
}

/**
 * Ordered feature coachmarks. First unseen matching hint is shown.
 */
export const FEATURE_HINTS: FeatureHintDefinition[] = [
  {
    id: 'network-sources',
    selector: '[data-feature-hint="network-sources"]',
    titleKey: 'feature_hints.network_sources_title',
    bodyKey: 'feature_hints.network_sources_body',
  },
  {
    id: 'edit-library-nav',
    selector: '[data-feature-hint="edit-library-nav"]',
    titleKey: 'feature_hints.edit_library_nav_title',
    bodyKey: 'feature_hints.edit_library_nav_body',
    ensureSidebarExpanded: true,
  },
  {
    id: 'drag-tags-between-cards',
    selector: '[data-feature-hint="drag-tags"]',
    titleKey: 'feature_hints.drag_tags_title',
    bodyKey: 'feature_hints.drag_tags_body',
    routeTypes: ['media'],
  },
  {
    // The tab row exists only with at least one open tab and with sidebar navigation (Tabs.vue
    // sets the attribute), so the hint waits for the first open tab.
    id: 'tabs-in-sidebar',
    selector: '[data-feature-hint="tabs-in-sidebar"]',
    titleKey: 'feature_hints.tabs_in_sidebar_title',
    bodyKey: 'feature_hints.tabs_in_sidebar_body',
    action: {
      labelKey: 'feature_hints.tabs_in_sidebar_action',
      run: async () => {
        // Loaded on use: e2e/helpers.ts imports this list under plain Node, where the API client
        // behind settingsService (import.meta) cannot load.
        const {setOption} = await import('@/services/settingsService')
        await setOption('1', 'tabsInSidebar')
      },
    },
  },
]

export function getFeatureHintById(id: string): FeatureHintDefinition | undefined {
  return FEATURE_HINTS.find((hint) => hint.id === id)
}
