import {typedApi} from '@/services/typedApi'
import {getApiErrorMessage} from '@/types/vue'
import {enrichStudioTagFromTpdb} from './studioEnrich'
import {refreshTagThumbDisplay} from '@/utils/tagThumbRefresh'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import type {Meta, Tag} from '@/types/stores'

export interface StudioAutoScrapeResult {
  success: boolean
  tagId: number
  tagName: string
  siteName?: string
  error?: 'not_found' | 'no_api_key' | 'api_error' | 'rate_limited'
  /** Concrete server / network message — shown next to the i18n error code. */
  errorDetail?: string
}

function classifyStudioError(error: unknown): Pick<StudioAutoScrapeResult, 'error' | 'errorDetail'> {
  const detail = getApiErrorMessage(error, '').trim()
  const message = detail || (error instanceof Error ? error.message : String(error || ''))
  if (/api key is not configured/i.test(message) || /TPDB_API_KEY/i.test(message)) {
    return {error: 'no_api_key', errorDetail: detail || undefined}
  }
  if (/rate limit|too many attempts|status code 429/i.test(message)) {
    return {error: 'rate_limited', errorDetail: detail || undefined}
  }
  return {error: 'api_error', errorDetail: detail || undefined}
}

/** Explicit user-triggered studio scrape (context menu / tag editor). */
export async function autoScrapeStudioTag({
  tag,
  meta,
}: {
  tag: Tag
  meta: Meta
}): Promise<StudioAutoScrapeResult> {
  const tagId = Number(tag.id)
  const tagName = String(tag.name || '')
  try {
    // Prefer a fresh copy so bookmark/synonyms checks see current DB state.
    let current = tag
    try {
      const response = await typedApi.getTagById(tagId)
      if (response.data) current = response.data
    } catch {
      // keep the caller copy
    }

    const ok = await enrichStudioTagFromTpdb({
      tag: current,
      meta,
      siteName: current.name || tagName,
    })

    if (ok) {
      const appStore = useAppStore()
      const itemsStore = useItemsStore()
      refreshTagThumbDisplay(itemsStore, appStore.dbPath, meta.id, tagId)
      return {
        success: true,
        tagId,
        tagName,
        siteName: current.name || tagName,
      }
    }

    return {success: false, tagId, tagName, error: 'not_found'}
  } catch (error) {
    console.warn('Studio auto scrape failed:', error)
    const classified = classifyStudioError(error)
    return {success: false, tagId, tagName, ...classified}
  }
}
