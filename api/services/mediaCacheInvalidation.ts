import {clearVisualDuplicateCache} from './visualDuplicateCache'
import { clearDynamicPlaylistsSummaryCache } from './dynamicPlaylistsSummaryCache'
import { clearInheritedFolderTagsCache } from './mediaInheritedFolderTags'
import { clearMediaListGroupingCache } from './mediaListGroupingCache'
import { clearMediaListTotalsCache } from './mediaListTotalsCache'
import { clearHomeNavCountsCache } from './homeNavCounts'
import { clearHomeSimilarCache } from './homeSimilar'
import { clearDbTtlCaches } from './dbTtlCache'
import { terminateFilterItemsWorker } from './filterItemsWorkerRunner'

export function invalidateMediaDerivedCaches(): void {
  clearVisualDuplicateCache()
  clearMediaListTotalsCache()
  clearMediaListGroupingCache()
  clearDynamicPlaylistsSummaryCache()
  clearInheritedFolderTagsCache()
  clearHomeNavCountsCache()
  clearHomeSimilarCache()
  clearDbTtlCaches()
  terminateFilterItemsWorker()
}
