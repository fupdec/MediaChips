import {typedApi} from '@/services/typedApi'
import type {Meta, Tag} from '@/types/stores'

export interface TpdbSiteProfile {
  id?: number | string
  uuid?: string
  name?: string
  short_name?: string
  url?: string
  description?: string
  logo?: string
  favicon?: string
  poster?: string
}

export interface StudioSiteImageSlots {
  /** Card / main thumb — prefer portrait poster over wide wordmark logos. */
  main: string | null
  /** Profile banner — prefer the wide logo. */
  header: string | null
}

function normalizeName(value: string | null | undefined): string {
  return String(value || '').trim().toLowerCase()
}

function firstUrl(...candidates: Array<string | null | undefined>): string | null {
  for (const candidate of candidates) {
    const url = String(candidate || '').trim()
    if (url) return url
  }
  return null
}

/**
 * Pick TPDB site images for tag slots.
 * Logos are usually wide wordmarks that look broken under the square card crop;
 * posters fit cards much better, and logos fit the header banner.
 */
export function pickStudioSiteImages(site: TpdbSiteProfile): StudioSiteImageSlots {
  return {
    main: firstUrl(site.poster, site.favicon, site.logo),
    header: firstUrl(site.logo, site.poster, site.favicon),
  }
}

function pickExactSite(sites: TpdbSiteProfile[], query: string): TpdbSiteProfile | null {
  const needle = normalizeName(query)
  if (!needle) return null
  return sites.find((site) => normalizeName(site.name) === needle)
    || sites.find((site) => normalizeName(site.short_name) === needle)
    || null
}

export async function fetchTpdbSiteProfile({
  siteId,
  siteName,
}: {
  siteId?: string | null
  siteName?: string | null
}): Promise<TpdbSiteProfile | null> {
  const id = String(siteId || '').trim()
  if (id) {
    const {data} = await typedApi.searchScraperSites({siteId: id})
    const site = Array.isArray(data?.data) ? data.data[0] : null
    if (site) return site as TpdbSiteProfile
  }

  const name = String(siteName || '').trim()
  if (!name) return null
  const {data} = await typedApi.searchScraperSites({q: name, page: 1})
  const list = Array.isArray(data?.data) ? data.data as TpdbSiteProfile[] : []
  return pickExactSite(list, name)
}

/**
 * Fill a newly created studio tag from ThePornDB site data (image, URL, short name).
 * Strict: only exact name/short_name matches when searching by name.
 */
export async function enrichStudioTagFromTpdb({
  tag,
  meta,
  siteId,
  siteName,
}: {
  tag: Tag
  meta: Meta
  siteId?: string | null
  siteName?: string | null
}): Promise<boolean> {
  const site = await fetchTpdbSiteProfile({siteId, siteName: siteName || tag.name})
  if (!site) return false

  const patch: Record<string, unknown> = {}
  const url = String(site.url || '').trim()
  if (url && !tag.bookmark) patch.bookmark = url

  const shortName = String(site.short_name || '').trim()
  if (shortName && !tag.synonyms) {
    const currentName = String(tag.name || '').trim()
    if (shortName.toLowerCase() !== currentName.toLowerCase()) {
      patch.synonyms = shortName
    }
  }

  if (Object.keys(patch).length) {
    await typedApi.updateEntity('tag', Number(tag.id), patch)
    Object.assign(tag, patch)
  }

  const images = pickStudioSiteImages(site)
  const tagId = Number(tag.id)
  if (images.main) {
    try {
      await typedApi.setTagImageSlot(tagId, 'main', {url: images.main, source: 'scraper'})
    } catch (error) {
      console.warn('Studio main image apply failed:', error)
    }
  }
  if (images.header && images.header !== images.main) {
    try {
      await typedApi.setTagImageSlot(tagId, 'header', {url: images.header, source: 'scraper'})
    } catch (error) {
      console.warn('Studio header image apply failed:', error)
    }
  }

  void meta
  return true
}
