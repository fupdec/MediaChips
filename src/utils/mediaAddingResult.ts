export type MediaAddingResultTab = 'added' | 'existing' | 'skipped' | 'errors'
export type MediaAddingResultCounts = Record<MediaAddingResultTab, number>

/** The tab worth opening: new files first, otherwise the reason why there are none. */
export function mediaAddingResultTab(counts: MediaAddingResultCounts): MediaAddingResultTab {
  return (['added', 'errors', 'existing', 'skipped'] as const).find((tab) => counts[tab] > 0) ?? 'added'
}

/** Results in the order of the tabs, without empty ones. */
export function mediaAddingResultSummary(counts: MediaAddingResultCounts): Array<{tab: MediaAddingResultTab, count: number}> {
  return (['added', 'existing', 'skipped', 'errors'] as const)
    .filter((tab) => counts[tab] > 0)
    .map((tab) => ({tab, count: counts[tab]}))
}
