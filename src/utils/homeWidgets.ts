export const HOME_WIDGET_IDS = [
  'stats',
  'extendedStats',
  'chartStats',
  'createdCalendar',
  'quickActions',
  'inbox',
  'unidentified',
  'continue',
  'similar',
  'favorites',
  'topViews',
  'markers',
  'moods',
  'rediscover',
  'yearRecap',
  'health',
  'topTags',
  'tagSpotlight',
  'recommendedColors',
] as const

export type HomeWidgetId = typeof HOME_WIDGET_IDS[number]

export const HOME_WIDGETS_WITH_LIMIT = [
  'inbox',
  'continue',
  'similar',
  'favorites',
  'topViews',
  'markers',
  'rediscover',
  'topTags',
] as const

export type HomeWidgetWithLimit = typeof HOME_WIDGETS_WITH_LIMIT[number]

export const TOP_TAGS_SORT_PRESETS = [
  'personal',
  'favorites',
  'recent',
  'views',
  'mediaCount',
  'category',
] as const

export type TopTagsSortPreset = typeof TOP_TAGS_SORT_PRESETS[number]

export interface TopTagsWidgetConfig {
  defaultMode: TopTagsSortPreset
  modeByMetaId: Record<string, TopTagsSortPreset>
  pinnedMetaIds: number[]
  hiddenMetaIds: number[]
}

export interface HomeWidgetsConfig {
  order: HomeWidgetId[]
  enabled: Record<HomeWidgetId, boolean>
  limits: Record<HomeWidgetWithLimit, number>
  collapsed: Record<string, boolean>
  /** Tints the widget cards with the primary colour (Vuetify's "tonal" look). */
  tonal: boolean
  topTags: TopTagsWidgetConfig
}

export const DEFAULT_TOP_TAGS_WIDGET_CONFIG: TopTagsWidgetConfig = {
  defaultMode: 'personal',
  modeByMetaId: {},
  pinnedMetaIds: [],
  hiddenMetaIds: [],
}

export const DEFAULT_HOME_WIDGETS_CONFIG: HomeWidgetsConfig = {
  // First-run / empty library: interactive widgets first (theme, add media, moods, health).
  // Charts/calendar stay off until there is something to plot.
  order: [
    'recommendedColors',
    'quickActions',
    'moods',
    'health',
    'inbox',
    'unidentified',
    'tagSpotlight',
    'continue',
    'similar',
    'favorites',
    'rediscover',
    'yearRecap',
    'chartStats',
    'createdCalendar',
    'stats',
    'extendedStats',
    'topViews',
    'markers',
    'topTags',
  ],
  enabled: {
    stats: false,
    extendedStats: false,
    chartStats: false,
    createdCalendar: false,
    quickActions: true,
    recommendedColors: true,
    inbox: true,
    unidentified: true,
    tagSpotlight: true,
    continue: true,
    similar: true,
    favorites: true,
    topViews: false,
    markers: false,
    moods: true,
    rediscover: true,
    yearRecap: true,
    health: true,
    topTags: false,
  },
  limits: {
    inbox: 12,
    continue: 12,
    similar: 12,
    favorites: 12,
    topViews: 12,
    markers: 8,
    rediscover: 12,
    topTags: 10,
  },
  collapsed: {
    extendedStats: false,
  },
  tonal: true,
  topTags: {
    defaultMode: DEFAULT_TOP_TAGS_WIDGET_CONFIG.defaultMode,
    modeByMetaId: {},
    pinnedMetaIds: [],
    hiddenMetaIds: [],
  },
}

function cloneDefaultConfig(): HomeWidgetsConfig {
  return {
    order: [...DEFAULT_HOME_WIDGETS_CONFIG.order],
    enabled: { ...DEFAULT_HOME_WIDGETS_CONFIG.enabled },
    limits: { ...DEFAULT_HOME_WIDGETS_CONFIG.limits },
    collapsed: { ...DEFAULT_HOME_WIDGETS_CONFIG.collapsed },
    tonal: DEFAULT_HOME_WIDGETS_CONFIG.tonal,
    topTags: {
      defaultMode: DEFAULT_TOP_TAGS_WIDGET_CONFIG.defaultMode,
      modeByMetaId: {},
      pinnedMetaIds: [],
      hiddenMetaIds: [],
    },
  }
}

const VALID_TOP_TAGS_PRESETS = new Set<string>(TOP_TAGS_SORT_PRESETS)

function isTopTagsPreset(value: unknown): value is TopTagsSortPreset {
  return typeof value === 'string' && VALID_TOP_TAGS_PRESETS.has(value)
}

function normalizePositiveIds(raw: unknown): number[] {
  if (!Array.isArray(raw)) return []
  const seen = new Set<number>()
  const out: number[] = []
  for (const item of raw) {
    const id = Number(item)
    if (Number.isInteger(id) && id > 0 && !seen.has(id)) {
      seen.add(id)
      out.push(id)
    }
  }
  return out
}

function mergeTopTagsConfig(raw: Partial<TopTagsWidgetConfig> | undefined): TopTagsWidgetConfig {
  const defaultMode = isTopTagsPreset(raw?.defaultMode)
    ? raw.defaultMode
    : DEFAULT_TOP_TAGS_WIDGET_CONFIG.defaultMode

  const modeByMetaId: Record<string, TopTagsSortPreset> = {}
  if (raw?.modeByMetaId && typeof raw.modeByMetaId === 'object') {
    for (const [key, value] of Object.entries(raw.modeByMetaId)) {
      const id = Number(key)
      if (Number.isInteger(id) && id > 0 && isTopTagsPreset(value)) {
        modeByMetaId[String(id)] = value
      }
    }
  }

  return {
    defaultMode,
    modeByMetaId,
    pinnedMetaIds: normalizePositiveIds(raw?.pinnedMetaIds),
    hiddenMetaIds: normalizePositiveIds(raw?.hiddenMetaIds),
  }
}

export function parseHomeWidgetsConfig(raw: string | HomeWidgetsConfig | null | undefined): HomeWidgetsConfig {
  if (!raw) return cloneDefaultConfig()

  try {
    const parsed = typeof raw === 'string' ? JSON.parse(raw) : raw
    return mergeHomeWidgetsConfig(parsed)
  } catch {
    return cloneDefaultConfig()
  }
}

export function mergeHomeWidgetsConfig(parsed: Partial<HomeWidgetsConfig> = {}): HomeWidgetsConfig {
  const base = cloneDefaultConfig()
  const known = new Set<string>(HOME_WIDGET_IDS)

  const order = Array.isArray(parsed.order)
    ? parsed.order.filter((id): id is HomeWidgetId => known.has(id))
    : [...base.order]

  for (const id of HOME_WIDGET_IDS) {
    if (!order.includes(id)) order.push(id)
  }

  const enabled = { ...base.enabled }
  if (parsed.enabled && typeof parsed.enabled === 'object') {
    for (const id of HOME_WIDGET_IDS) {
      if (typeof parsed.enabled[id] === 'boolean') {
        enabled[id] = parsed.enabled[id]
      }
    }
  }

  const limits = { ...base.limits }
  if (parsed.limits && typeof parsed.limits === 'object') {
    for (const id of HOME_WIDGETS_WITH_LIMIT) {
      const value = Number(parsed.limits[id])
      if (Number.isFinite(value)) {
        limits[id] = Math.min(Math.max(Math.round(value), 4), 24)
      }
    }
  }

  const collapsed = { ...base.collapsed }
  if (parsed.collapsed && typeof parsed.collapsed === 'object') {
    for (const id of Object.keys(collapsed)) {
      if (typeof parsed.collapsed[id] === 'boolean') {
        collapsed[id] = parsed.collapsed[id]
      }
    }
  }

  const tonal = typeof parsed.tonal === 'boolean' ? parsed.tonal : base.tonal
  const topTags = mergeTopTagsConfig(parsed.topTags)

  return { order, enabled, limits, collapsed, tonal, topTags }
}

export function serializeHomeWidgetsConfig(config: Partial<HomeWidgetsConfig>): string {
  return JSON.stringify(mergeHomeWidgetsConfig(config))
}

export function setHomeWidgetCollapsed(
  rawConfig: string | HomeWidgetsConfig | null | undefined,
  widgetId: string,
  isCollapsed: boolean,
): string {
  const config = mergeHomeWidgetsConfig(parseHomeWidgetsConfig(rawConfig))
  if (config.collapsed[widgetId] !== undefined) {
    config.collapsed[widgetId] = isCollapsed
  }
  return serializeHomeWidgetsConfig(config)
}

export function updateHomeTopTagsConfig(
  rawConfig: string | HomeWidgetsConfig | null | undefined,
  updater: (current: TopTagsWidgetConfig) => TopTagsWidgetConfig,
): string {
  const config = mergeHomeWidgetsConfig(parseHomeWidgetsConfig(rawConfig))
  config.topTags = mergeTopTagsConfig(updater(config.topTags))
  return serializeHomeWidgetsConfig(config)
}

export type HomeBlock = 'hints' | 'widgets'

/**
 * Welcome, network and install hints lead only in an empty library; otherwise recent files and the
 * Inbox do. An unknown size (still loading) counts as filled, so the usual case does not jump.
 */
export function homeBlockOrder(mediaTotal: number | null): HomeBlock[] {
  return mediaTotal === 0 ? ['hints', 'widgets'] : ['widgets', 'hints']
}

const FILES_FIRST = ['inbox', 'unidentified', 'continue']

/**
 * The default order suits an empty library (theme and import first). With files in it, new and
 * unfinished ones lead, unless the user arranged the widgets themselves.
 */
export function homeWidgetOrder(enabled: string[], mediaTotal: number | null): string[] {
  const position = (id: string) => (DEFAULT_HOME_WIDGETS_CONFIG.order as string[]).indexOf(id)
  const arranged = enabled.some((id, index) => index > 0 && position(id) < position(enabled[index - 1]))
  if (mediaTotal === 0 || arranged) return enabled
  return [
    ...enabled.filter(id => FILES_FIRST.includes(id)),
    ...enabled.filter(id => !FILES_FIRST.includes(id)),
  ]
}
