import {compareSemver, normalizeVersion, parseVersionParts} from '@/utils/changelogParser'

/** What a highlight card does when its button is pressed. */
export type WhatsNewAction =
  | {kind: 'route'; to: string}
  /** The media list of the default media type (the bare /media route renders an empty page). */
  | {kind: 'media'}
  | {kind: 'pro'}

export type WhatsNewHighlight = {
  id: string
  /** Bold title of the CHANGELOG bullet this card covers; `scripts/release.test.mjs` checks it. */
  changelogTitle: string
  /** First release that contains the feature; the card shows for updates that cross it. */
  sinceVersion: string
  /** Lower comes first. */
  priority: number
  icon: string
  titleKey: string
  bodyKey: string
  actionKey: string
  action: WhatsNewAction
  /** Hidden in store builds that strip the adult plugin. */
  hideInSfw?: boolean
  /** Only while a Pro trial is running; the body gets `{days}`. */
  requiresTrial?: boolean
}

export const MAX_WHATS_NEW_HIGHLIGHTS = 3

/**
 * Curated "try it" cards for the What's new dialog, separate from the raw changelog.
 * Add an entry when a release brings something users should discover, not for every fix.
 */
export const WHATS_NEW_HIGHLIGHTS: WhatsNewHighlight[] = [
  {
    id: 'quick-filters',
    changelogTitle: 'Quick filters',
    sinceVersion: '2.2.0',
    priority: 10,
    icon: 'filter-variant',
    titleKey: 'whats_new_highlights.quick_filters_title',
    bodyKey: 'whats_new_highlights.quick_filters_body',
    actionKey: 'whats_new_highlights.quick_filters_action',
    action: {kind: 'media'},
  },
  {
    id: 'pro-trial',
    changelogTitle: 'Pro features with a 30-day trial',
    sinceVersion: '2.2.0',
    priority: 20,
    icon: 'star-circle-outline',
    titleKey: 'whats_new_highlights.pro_trial_title',
    bodyKey: 'whats_new_highlights.pro_trial_body',
    actionKey: 'whats_new_highlights.pro_trial_action',
    action: {kind: 'pro'},
    requiresTrial: true,
  },
]

/**
 * Bold "Added" bullets of the release that deliberately get no card (e.g. the card mechanism
 * itself). Every other one needs a highlight, or the release test fails.
 */
export const WHATS_NEW_SKIPPED_CHANGELOG_TITLES: string[] = [
  'What\'s new highlights',
  'Tabs',
]

export type PickHighlightsInput = {
  /** Version the user last saw the dialog for. */
  lastSeenVersion: string
  currentVersion: string
  isSfw: boolean
  /** Days left of a running trial; null when there is none (registered, grandfathered, expired). */
  trialDaysLeft: number | null
  highlights?: WhatsNewHighlight[]
  limit?: number
}

/** Cards for features introduced after `lastSeenVersion` and up to `currentVersion`, best first. */
export function pickWhatsNewHighlights(input: PickHighlightsInput): WhatsNewHighlight[] {
  const {
    lastSeenVersion,
    currentVersion,
    isSfw,
    trialDaysLeft,
    highlights = WHATS_NEW_HIGHLIGHTS,
    limit = MAX_WHATS_NEW_HIGHLIGHTS,
  } = input
  const last = normalizeVersion(lastSeenVersion)
  const current = normalizeVersion(currentVersion)
  if (!last || !current) return []

  return highlights
    .filter((item) => {
      const since = normalizeVersion(item.sinceVersion)
      if (compareSemver(since, last) <= 0 || compareSemver(since, current) > 0) return false
      if (item.hideInSfw && isSfw) return false
      if (item.requiresTrial && !(trialDaysLeft != null && trialDaysLeft > 0)) return false
      return true
    })
    .sort((a, b) => a.priority - b.priority)
    .slice(0, Math.max(0, limit))
}

/** Key stored in `seenFeatureHints` once a card was used or closed, so it leaves Home for good. */
export function highlightSeenKey(id: string): string {
  return `whatsnew:${id}`
}

export type PickHomeHighlightsInput = {
  currentVersion: string
  isSfw: boolean
  trialDaysLeft: number | null
  /** Contents of `seenFeatureHints`. */
  seenHintIds: string[]
  highlights?: WhatsNewHighlight[]
  limit?: number
}

/**
 * Cards for Home: features of the running minor release (2.2.x shows 2.2.0 cards) that were not
 * opened or closed yet. Unlike the dialog it does not depend on the last seen version, because
 * closing the dialog already moves that forward.
 */
export function pickHomeHighlights(input: PickHomeHighlightsInput): WhatsNewHighlight[] {
  const {
    currentVersion,
    isSfw,
    trialDaysLeft,
    seenHintIds,
    highlights = WHATS_NEW_HIGHLIGHTS,
    limit = MAX_WHATS_NEW_HIGHLIGHTS,
  } = input
  const current = normalizeVersion(currentVersion)
  if (!current) return []
  const [major, minor] = parseVersionParts(current)
  const seen = new Set(seenHintIds)

  return highlights
    .filter((item) => {
      const since = normalizeVersion(item.sinceVersion)
      const [sinceMajor, sinceMinor] = parseVersionParts(since)
      if (sinceMajor !== major || sinceMinor !== minor || compareSemver(since, current) > 0) return false
      if (seen.has(highlightSeenKey(item.id))) return false
      if (item.hideInSfw && isSfw) return false
      if (item.requiresTrial && !(trialDaysLeft != null && trialDaysLeft > 0)) return false
      return true
    })
    .sort((a, b) => a.priority - b.priority)
    .slice(0, Math.max(0, limit))
}
